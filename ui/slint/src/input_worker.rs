//! Управление жизненным циклом Input backend worker.
//!
//! UI владеет только этим handle и может запросить остановку или проверить
//! результат. Отдельный supervisor владеет JoinHandle worker и выполняет join,
//! поэтому завершение worker не блокирует UI event loop.

use std::{
    any::Any,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

const STARTING: u8 = 0;
const RUNNING: u8 = 1;
const STOP_REQUESTED: u8 = 2;
const STOPPED: u8 = 3;
const FAILED: u8 = 4;

/// Наблюдаемое состояние worker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputWorkerState {
    Starting,
    Running,
    StopRequested,
    Stopped,
    Failed,
}

impl InputWorkerState {
    fn from_raw(value: u8) -> Self {
        match value {
            STARTING => Self::Starting,
            RUNNING => Self::Running,
            STOP_REQUESTED => Self::StopRequested,
            STOPPED => Self::Stopped,
            FAILED => Self::Failed,
            _ => unreachable!("неизвестное состояние Input worker"),
        }
    }
}

/// Итог работы потока. Panic не теряется и отличается от штатной ошибки backend.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InputWorkerExit {
    Completed,
    Failed(String),
    Panicked(String),
    SpawnFailed(String),
}

struct ShutdownSignal {
    requested: AtomicBool,
    lock: Mutex<()>,
    wake: Condvar,
}

impl ShutdownSignal {
    fn new() -> Self {
        Self {
            requested: AtomicBool::new(false),
            lock: Mutex::new(()),
            wake: Condvar::new(),
        }
    }

    fn request(&self) {
        // Один mutex защищает пару predicate + Condvar от потерянного пробуждения.
        let _guard = self.lock.lock().unwrap_or_else(|error| error.into_inner());
        self.requested.store(true, Ordering::Release);
        self.wake.notify_all();
    }

    fn is_requested(&self) -> bool {
        self.requested.load(Ordering::Acquire)
    }

    fn wait(&self) {
        let mut guard = self.lock.lock().unwrap_or_else(|error| error.into_inner());
        while !self.requested.load(Ordering::Acquire) {
            guard = self.wake.wait(guard).unwrap_or_else(|error| error.into_inner());
        }
    }
}

/// Контекст, передаваемый worker-функции.
#[derive(Clone)]
pub struct InputWorkerContext {
    shutdown: Arc<ShutdownSignal>,
}

impl InputWorkerContext {
    /// Проверяет запрос остановки без блокировки.
    pub fn shutdown_requested(&self) -> bool {
        self.shutdown.is_requested()
    }

    /// Засыпает до запроса остановки без busy-wait.
    pub fn wait_for_shutdown(&self) {
        self.shutdown.wait();
    }
}

/// Единственный handle, который получает владелец backend/UI.
pub struct InputBackendHandle {
    shutdown: Arc<ShutdownSignal>,
    state: Arc<AtomicU8>,
    result_rx: Receiver<InputWorkerExit>,
    result: Option<InputWorkerExit>,
}

impl InputBackendHandle {
    /// Запускает supervisor и worker. Supervisor владеет JoinHandle worker
    /// и всегда обрабатывает результат join вне UI-потока.
    pub fn spawn<F>(worker: F) -> std::io::Result<Self>
    where
        F: FnOnce(InputWorkerContext) -> Result<(), String> + Send + 'static,
    {
        let shutdown = Arc::new(ShutdownSignal::new());
        let state = Arc::new(AtomicU8::new(STARTING));
        let (result_tx, result_rx) = mpsc::sync_channel(1);

        let supervisor_shutdown = Arc::clone(&shutdown);
        let supervisor_state = Arc::clone(&state);
        thread::Builder::new()
            .name("morph-input-supervisor".to_owned())
            .spawn(move || {
                let worker_shutdown = Arc::clone(&supervisor_shutdown);
                let worker = thread::Builder::new()
                    .name("morph-input-worker".to_owned())
                    .spawn(move || worker(InputWorkerContext { shutdown: worker_shutdown }));

                let worker = match worker {
                    Ok(worker) => worker,
                    Err(error) => {
                        supervisor_state.store(FAILED, Ordering::Release);
                        let _ = result_tx.send(InputWorkerExit::SpawnFailed(error.to_string()));
                        return;
                    }
                };

                // Не перезаписываем STOP_REQUESTED, если UI запросил остановку
                // ещё до того, как supervisor успел запустить worker.
                let _ = supervisor_state.compare_exchange(
                    STARTING,
                    RUNNING,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );

                let outcome = match worker.join() {
                    Ok(Ok(())) => InputWorkerExit::Completed,
                    Ok(Err(message)) => InputWorkerExit::Failed(message),
                    Err(payload) => InputWorkerExit::Panicked(panic_message(payload)),
                };

                let terminal_state = match outcome {
                    InputWorkerExit::Completed => STOPPED,
                    InputWorkerExit::Failed(_)
                    | InputWorkerExit::Panicked(_)
                    | InputWorkerExit::SpawnFailed(_) => FAILED,
                };
                supervisor_state.store(terminal_state, Ordering::Release);
                let _ = result_tx.send(outcome);
            })?;

        Ok(Self {
            shutdown,
            state,
            result_rx,
            result: None,
        })
    }

    /// Запрашивает остановку. Возвращает true только при первом переходе.
    /// Повторный вызов безопасен и не создаёт повторных операций завершения.
    pub fn request_shutdown(&self) -> bool {
        loop {
            let current = self.state.load(Ordering::Acquire);
            match current {
                STARTING | RUNNING => {
                    if self.state.compare_exchange(
                        current,
                        STOP_REQUESTED,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    ).is_ok() {
                        self.shutdown.request();
                        return true;
                    }
                }
                STOP_REQUESTED => {
                    self.shutdown.request();
                    return false;
                }
                STOPPED | FAILED => return false,
                _ => unreachable!("неизвестное состояние Input worker"),
            }
        }
    }

    pub fn state(&self) -> InputWorkerState {
        InputWorkerState::from_raw(self.state.load(Ordering::Acquire))
    }

    /// Неблокирующая проверка результата для UI/event loop.
    pub fn try_take_exit(&mut self) -> Option<&InputWorkerExit> {
        if self.result.is_none() {
            if let Ok(result) = self.result_rx.try_recv() {
                self.result = Some(result);
            }
        }
        self.result.as_ref()
    }

    /// Блокирующее ожидание предназначено только для тестов или supervisor,
    /// но не для Slint callback и не для UI-потока.
    pub fn wait_for_exit(&mut self, timeout: Duration) -> Option<&InputWorkerExit> {
        if self.result.is_none() {
            match self.result_rx.recv_timeout(timeout) {
                Ok(result) => self.result = Some(result),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
            }
        }
        self.result.as_ref()
    }
}

impl Drop for InputBackendHandle {
    fn drop(&mut self) {
        // Handle не join-ит поток. Supervisor остаётся владельцем JoinHandle
        // и завершит join после того, как worker обработает shutdown.
        let _ = self.request_shutdown();
    }
}

fn panic_message(payload: Box<dyn Any + Send + 'static>) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else if let Some(message) = payload.downcast_ref::<&'static str>() {
        (*message).to_owned()
    } else {
        "worker завершился panic с неизвестным сообщением".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::{InputBackendHandle, InputWorkerExit, InputWorkerState};
    use std::{
        sync::mpsc,
        thread,
        time::Duration,
    };

    #[test]
    fn shutdown_wakes_worker_without_busy_wait_and_reports_completion() {
        let mut handle = InputBackendHandle::spawn(|context| {
            context.wait_for_shutdown();
            Ok(())
        }).unwrap();

        assert!(handle.request_shutdown());
        assert!(!handle.request_shutdown());
        assert_eq!(
            handle.wait_for_exit(Duration::from_secs(2)),
            Some(&InputWorkerExit::Completed),
        );
        assert_eq!(handle.state(), InputWorkerState::Stopped);
    }

    #[test]
    fn worker_error_is_reported_as_failed() {
        let mut handle = InputBackendHandle::spawn(|_| {
            Err("ошибка fake backend".to_owned())
        }).unwrap();

        assert_eq!(
            handle.wait_for_exit(Duration::from_secs(2)),
            Some(&InputWorkerExit::Failed("ошибка fake backend".to_owned())),
        );
        assert_eq!(handle.state(), InputWorkerState::Failed);
    }

    #[test]
    fn worker_panic_is_reported_after_join() {
        let mut handle = InputBackendHandle::spawn(|_| -> Result<(), String> {
            panic!("контрольная паника worker");
        }).unwrap();

        assert_eq!(
            handle.wait_for_exit(Duration::from_secs(2)),
            Some(&InputWorkerExit::Panicked("контрольная паника worker".to_owned())),
        );
        assert_eq!(handle.state(), InputWorkerState::Failed);
    }

    #[test]
    fn dropping_handle_requests_shutdown_and_supervisor_finishes_worker() {
        let (finished_tx, finished_rx) = mpsc::channel();
        let handle = InputBackendHandle::spawn(move |context| {
            context.wait_for_shutdown();
            finished_tx.send(()).unwrap();
            Ok(())
        }).unwrap();

        drop(handle);
        finished_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn shutdown_requested_during_startup_is_not_overwritten_by_running_state() {
        let (started_tx, started_rx) = mpsc::channel();
        let mut handle = InputBackendHandle::spawn(move |context| {
            started_tx.send(()).unwrap();
            context.wait_for_shutdown();
            Ok(())
        }).unwrap();

        assert!(handle.request_shutdown());
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            handle.wait_for_exit(Duration::from_secs(2)),
            Some(&InputWorkerExit::Completed),
        );
        assert_eq!(handle.state(), InputWorkerState::Stopped);
    }

    #[test]
    fn exit_result_is_cached_and_can_be_observed_repeatedly() {
        let mut handle = InputBackendHandle::spawn(|_| Ok(())).unwrap();
        thread::sleep(Duration::from_millis(10));

        assert_eq!(handle.try_take_exit(), Some(&InputWorkerExit::Completed));
        assert_eq!(handle.try_take_exit(), Some(&InputWorkerExit::Completed));
    }
}
