//! Коалесцирующий контракт пробуждения SPSC consumer.
//!
//! Очередь остаётся источником истины. Этот модуль управляет только постановкой
//! уведомления и закрытием гонки между опустошением очереди и новой публикацией.
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

const IDLE: u8 = 0;
const PENDING: u8 = 1;
const FAILED: u8 = 2;

/// Причина, по которой новое уведомление не было поставлено.
#[derive(Debug, Eq, PartialEq)]
pub enum NotifyError<E> {
    /// Event loop или другой dispatcher отказался принять callback.
    Dispatch(E),
    /// Dispatcher уже переведён в терминальное состояние.
    Stopped,
}

/// Разделяемое состояние coalescing-notifier.
/// Клонирование handle безопасно: одновременно может существовать много producer-side ссылок.
#[derive(Clone, Debug)]
pub struct InputWakeupGate {
    state: Arc<AtomicU8>,
}

impl Default for InputWakeupGate {
    fn default() -> Self {
        Self::new()
    }
}

impl InputWakeupGate {
    pub fn new() -> Self {
        Self { state: Arc::new(AtomicU8::new(IDLE)) }
    }

    /// Запрашивает callback только при переходе IDLE → PENDING.
    /// Повторные запросы объединяются в уже поставленное уведомление.
    pub fn notify<E>(&self, dispatch: impl FnOnce() -> Result<(), E>) -> Result<bool, NotifyError<E>> {
        match self.state.compare_exchange(IDLE, PENDING, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => match dispatch() {
                Ok(()) => Ok(true),
                Err(error) => {
                    self.state.store(FAILED, Ordering::Release);
                    Err(NotifyError::Dispatch(error))
                }
            },
            Err(PENDING) => Ok(false),
            Err(FAILED) => Err(NotifyError::Stopped),
            Err(_) => unreachable!("неизвестное состояние notifier"),
        }
    }

    /// Вызывается consumer после полного drain очереди.
    ///
    /// Сначала снимает PENDING, затем повторно проверяет очередь. Если между
    /// drain и reset пришло событие, оно будет найдено здесь; если событие
    /// пришло после reset, producer сам выполнит переход IDLE → PENDING.
    /// Поэтому событие не теряется ни в одном из двух порядков.
    pub fn finish_drain<E>(
        &self,
        queue_is_empty: impl FnOnce() -> bool,
        dispatch: impl FnOnce() -> Result<(), E>,
    ) -> Result<bool, NotifyError<E>> {
        match self.state.load(Ordering::Acquire) {
            FAILED => return Err(NotifyError::Stopped),
            PENDING => {}
            IDLE => {
                // Допускаем повторный вызов после пустого drain.
                if queue_is_empty() {
                    return Ok(false);
                }
                return self.notify(dispatch);
            }
            _ => unreachable!("неизвестное состояние notifier"),
        }

        if self.state.compare_exchange(PENDING, IDLE, Ordering::AcqRel, Ordering::Acquire).is_err() {
            return Err(NotifyError::Stopped);
        }
        if queue_is_empty() {
            Ok(false)
        } else {
            self.notify(dispatch)
        }
    }

    /// Терминально останавливает notifier, например при закрытии event loop.
    pub fn stop(&self) {
        self.state.store(FAILED, Ordering::Release);
    }


    /// Ставит callback в event loop Slint, не связывая сам SPSC-транспорт с UI.
    ///
    /// Если event loop уже закрывается и Slint отклоняет callback, состояние
    /// notifier становится терминальным. Владелец worker должен обработать
    /// ошибку и запросить штатное завершение потока.
    pub fn notify_slint<F>(
        &self,
        callback: F,
    ) -> Result<bool, NotifyError<slint::EventLoopError>>
    where
        F: FnOnce() + Send + 'static,
    {
        self.notify(|| slint::invoke_from_event_loop(callback))
    }

    pub fn is_pending(&self) -> bool {
        self.state.load(Ordering::Acquire) == PENDING
    }

    pub fn is_stopped(&self) -> bool {
        self.state.load(Ordering::Acquire) == FAILED
    }
}

#[cfg(test)]
mod tests {
    use super::{InputWakeupGate, NotifyError};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn repeated_producer_notifications_are_coalesced() {
        let gate = InputWakeupGate::new();
        let calls = AtomicUsize::new(0);
        assert_eq!(gate.notify(|| { calls.fetch_add(1, Ordering::SeqCst); Ok::<_, ()>(()) }), Ok(true));
        assert_eq!(gate.notify(|| { calls.fetch_add(1, Ordering::SeqCst); Ok::<_, ()>(()) }), Ok(false));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(gate.is_pending());
    }

    #[test]
    fn event_arriving_before_pending_reset_is_redispatched() {
        let gate = InputWakeupGate::new();
        let calls = AtomicUsize::new(0);
        gate.notify(|| Ok::<_, ()>(())).unwrap();
        // Модель: очередь пополнилась после drain, но до reset pending.
        assert_eq!(gate.finish_drain(
            || false,
            || { calls.fetch_add(1, Ordering::SeqCst); Ok::<_, ()>(()) },
        ), Ok(true));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(gate.is_pending());
    }

    #[test]
    fn event_arriving_after_pending_reset_can_schedule_itself() {
        let gate = InputWakeupGate::new();
        gate.notify(|| Ok::<_, ()>(())).unwrap();
        assert_eq!(gate.finish_drain(|| true, || Ok::<_, ()>(())), Ok(false));
        assert_eq!(gate.notify(|| Ok::<_, ()>(())), Ok(true));
        assert!(gate.is_pending());
    }

    #[test]
    fn dispatch_failure_is_terminal_and_not_retried() {
        let gate = InputWakeupGate::new();
        assert_eq!(gate.notify(|| Err::<(), _>("event loop closed")), Err(NotifyError::Dispatch("event loop closed")));
        assert!(gate.is_stopped());
        assert_eq!(gate.notify(|| Ok::<_, ()>(())), Err(NotifyError::Stopped));
        assert_eq!(gate.finish_drain(|| false, || Ok::<_, ()>(())), Err(NotifyError::Stopped));
    }

    #[test]
    fn explicit_stop_is_visible_to_all_handles() {
        let gate = InputWakeupGate::new();
        let worker_handle = gate.clone();
        worker_handle.stop();
        assert!(gate.is_stopped());
        assert_eq!(gate.notify(|| Ok::<_, ()>(())), Err(NotifyError::Stopped));
    }

    #[test]
    fn cloned_handles_share_one_pending_state() {
        let gate = InputWakeupGate::new();
        let producer = Arc::new(gate.clone());
        let calls = AtomicUsize::new(0);
        producer.notify(|| { calls.fetch_add(1, Ordering::SeqCst); Ok::<_, ()>(()) }).unwrap();
        gate.notify(|| { calls.fetch_add(1, Ordering::SeqCst); Ok::<_, ()>(()) }).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[test]
    fn concurrent_producers_schedule_exactly_one_callback() {
        use std::sync::Barrier;
        use std::thread;

        const PRODUCERS: usize = 16;
        let gate = InputWakeupGate::new();
        let start = Arc::new(Barrier::new(PRODUCERS + 1));
        let dispatches = Arc::new(AtomicUsize::new(0));
        let mut workers = Vec::new();

        for _ in 0..PRODUCERS {
            let gate = gate.clone();
            let start = Arc::clone(&start);
            let dispatches = Arc::clone(&dispatches);
            workers.push(thread::spawn(move || {
                start.wait();
                gate.notify(|| {
                    dispatches.fetch_add(1, Ordering::SeqCst);
                    Ok::<_, ()>(())
                }).unwrap()
            }));
        }

        start.wait();
        let scheduled = workers.into_iter().map(|worker| worker.join().unwrap()).filter(|scheduled| *scheduled).count();
        assert_eq!(scheduled, 1);
        assert_eq!(dispatches.load(Ordering::SeqCst), 1);
        assert!(gate.is_pending());
    }

    #[test]
    fn concurrent_publication_before_queue_recheck_is_redispatched() {
        use std::sync::{Barrier, atomic::AtomicBool};
        use std::thread;

        let gate = InputWakeupGate::new();
        gate.notify(|| Ok::<_, ()>(())).unwrap();
        let queued = Arc::new(AtomicBool::new(false));
        let rendezvous = Arc::new(Barrier::new(2));
        let producer_queued = Arc::clone(&queued);
        let producer_barrier = Arc::clone(&rendezvous);

        let producer = thread::spawn(move || {
            producer_barrier.wait();
            producer_queued.store(true, Ordering::Release);
            producer_barrier.wait();
        });

        let dispatches = AtomicUsize::new(0);
        let result = gate.finish_drain(
            || {
                // finish_drain уже сбросил PENDING перед входом в эту проверку.
                rendezvous.wait();
                rendezvous.wait();
                !queued.load(Ordering::Acquire)
            },
            || {
                dispatches.fetch_add(1, Ordering::SeqCst);
                Ok::<_, ()>(())
            },
        );
        producer.join().unwrap();

        assert_eq!(result, Ok(true));
        assert_eq!(dispatches.load(Ordering::SeqCst), 1);
        assert!(gate.is_pending());
    }

    #[test]
    fn concurrent_publication_after_empty_recheck_schedules_new_callback() {
        use std::sync::mpsc;
        use std::thread;

        let gate = InputWakeupGate::new();
        gate.notify(|| Ok::<_, ()>(())).unwrap();
        let producer_gate = gate.clone();
        let (continue_tx, continue_rx) = mpsc::channel();

        let producer = thread::spawn(move || {
            continue_rx.recv().unwrap();
            producer_gate.notify(|| Ok::<_, ()>(()))
        });

        // Пустая проверка уже завершилась, и finish_drain вернул управление.
        assert_eq!(gate.finish_drain(|| true, || Ok::<_, ()>(())), Ok(false));
        continue_tx.send(()).unwrap();
        assert_eq!(producer.join().unwrap(), Ok(true));
        assert!(gate.is_pending());
    }

    #[test]
    fn stop_racing_with_pending_reset_never_resurrects_notifier() {
        use std::sync::Barrier;
        use std::thread;

        for _ in 0..128 {
            let gate = InputWakeupGate::new();
            gate.notify(|| Ok::<_, ()>(())).unwrap();
            let rendezvous = Arc::new(Barrier::new(3));

            let consumer_gate = gate.clone();
            let consumer_barrier = Arc::clone(&rendezvous);
            let consumer = thread::spawn(move || {
                consumer_gate.finish_drain(
                    || {
                        consumer_barrier.wait();
                        true
                    },
                    || Ok::<_, ()>(()),
                )
            });

            let stop_gate = gate.clone();
            let stop_barrier = Arc::clone(&rendezvous);
            let stopper = thread::spawn(move || {
                stop_barrier.wait();
                stop_gate.stop();
            });

            rendezvous.wait();
            let result = consumer.join().unwrap();
            stopper.join().unwrap();

            assert!(matches!(result, Ok(false) | Err(NotifyError::Stopped)));
            assert!(gate.is_stopped());
            assert!(!gate.is_pending());
        }
    }

    #[test]
    fn dispatch_failure_racing_with_another_producer_is_terminal() {
        use std::sync::{Barrier, mpsc};
        use std::thread;

        let gate = InputWakeupGate::new();
        let entered_dispatch = Arc::new(Barrier::new(2));
        let (release_tx, release_rx) = mpsc::channel();
        let failing_gate = gate.clone();
        let entered = Arc::clone(&entered_dispatch);

        let failing_producer = thread::spawn(move || {
            failing_gate.notify(|| {
                entered.wait();
                release_rx.recv().unwrap();
                Err::<(), _>("event loop closed")
            })
        });

        entered_dispatch.wait();
        assert_eq!(gate.notify(|| Ok::<_, ()>(())), Ok(false));
        release_tx.send(()).unwrap();
        assert_eq!(
            failing_producer.join().unwrap(),
            Err(NotifyError::Dispatch("event loop closed"))
        );
        assert!(gate.is_stopped());
        assert_eq!(gate.notify(|| Ok::<_, ()>(())), Err(NotifyError::Stopped));
    }

}
