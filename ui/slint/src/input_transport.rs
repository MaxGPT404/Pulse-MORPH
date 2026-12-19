//! Потокобезопасный SPSC-транспорт событий ввода.
//!
//! Это изолированный host-прототип транспорта. Он не создаёт worker thread,
//! не выбирает Linux API и пока не реализует handshake восстановления.
use rtrb::{Consumer, Producer, RingBuffer};
use crate::input_adapter::{AdapterEvent, DeviceId};

const EMERGENCY_CAPACITY: usize = 1;
const MAX_ERROR_MESSAGE_BYTES: usize = 256;

/// Результат неблокирующей публикации обычного события.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PublishOutcome {
    Published,
    /// Обычная очередь была заполнена; producer остановлен, BackendError помещён
    /// в отдельный аварийный слот после всех уже опубликованных событий.
    OverflowSignaled,
    /// После терминальной ошибки обычная публикация запрещена.
    AlreadyStopped,
}

/// Ошибка конфигурации транспорта.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransportConfigError {
    ZeroCapacity,
}

/// Единственный producer. Экземпляр должен принадлежать одному worker thread.
pub struct SpscInputProducer {
    events: Producer<AdapterEvent>,
    emergency: Producer<AdapterEvent>,
    stopped: bool,
}

/// Единственный consumer. Его методы не ожидают появления событий.
pub struct SpscInputConsumer {
    events: Consumer<AdapterEvent>,
    emergency: Consumer<AdapterEvent>,
}

/// Создаёт две независимые SPSC-очереди: обычную и аварийный слот ёмкостью 1.
pub fn spsc_input_queue(
    capacity: usize,
) -> Result<(SpscInputProducer, SpscInputConsumer), TransportConfigError> {
    if capacity == 0 {
        return Err(TransportConfigError::ZeroCapacity);
    }
    let (events_tx, events_rx) = RingBuffer::new(capacity);
    let (emergency_tx, emergency_rx) = RingBuffer::new(EMERGENCY_CAPACITY);
    Ok((
        SpscInputProducer { events: events_tx, emergency: emergency_tx, stopped: false },
        SpscInputConsumer { events: events_rx, emergency: emergency_rx },
    ))
}

impl SpscInputProducer {
    /// Публикует событие без ожидания. При переполнении переводит транспорт
    /// в терминальное состояние и резервирует ровно один BackendError.
    pub fn try_publish(&mut self, event: AdapterEvent) -> PublishOutcome {
        if self.stopped {
            return PublishOutcome::AlreadyStopped;
        }
        match self.events.push(event) {
            Ok(()) => PublishOutcome::Published,
            Err(_) => {
                self.stopped = true;
                self.publish_emergency_error("input event transport overflow".to_owned());
                PublishOutcome::OverflowSignaled
            }
        }
    }

    /// Завершает текущую генерацию событий терминальной ошибкой backend.
    /// Возвращает false, если producer уже остановлен.
    pub fn fail_backend(&mut self, message: impl Into<String>) -> bool {
        if self.stopped {
            return false;
        }
        self.stopped = true;
        self.publish_emergency_error(bound_message(message.into()));
        true
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    fn publish_emergency_error(&mut self, message: String) {
        // Один producer и флаг stopped гарантируют не более одной записи.
        // Отдельная очередь ёмкостью 1 не зависит от заполненности основной.
        let result = self.emergency.push(AdapterEvent::BackendError { message });
        debug_assert!(result.is_ok(), "аварийный слот SPSC должен быть свободен");
    }
}

impl SpscInputConsumer {
    /// Возвращает старейшее обычное событие; BackendError виден только после
    /// опустошения обычной очереди. Пустая очередь означает «пока нет события».
    pub fn try_pop(&mut self) -> Option<AdapterEvent> {
        self.events.pop().ok().or_else(|| self.emergency.pop().ok())
    }

    pub fn is_empty(&mut self) -> bool {
        self.events.is_empty() && self.emergency.is_empty()
    }
}

fn bound_message(mut message: String) -> String {
    if message.len() > MAX_ERROR_MESSAGE_BYTES {
        let mut end = MAX_ERROR_MESSAGE_BYTES;
        while !message.is_char_boundary(end) {
            end -= 1;
        }
        message.truncate(end);
    }
    message
}

#[cfg(test)]
mod tests {
    use super::{PublishOutcome, TransportConfigError, spsc_input_queue};
    use crate::input_adapter::{AdapterEvent, DeviceId, InputValue};
    use std::{thread, time::Duration};

    fn event(sequence: u64) -> AdapterEvent {
        AdapterEvent::Input {
            device_id: DeviceId(1),
            timestamp: Duration::from_nanos(sequence),
            value: InputValue::Axis { axis_id: "STICK_LEFT_X".into(), value: 0.0 },
        }
    }

    fn sequence(event: AdapterEvent) -> u64 {
        match event {
            AdapterEvent::Input { timestamp, .. } => timestamp.as_nanos() as u64,
            other => panic!("ожидалось Input, получено {other:?}"),
        }
    }

    #[test]
    fn rejects_zero_capacity() {
        assert_eq!(spsc_input_queue(0).err(), Some(TransportConfigError::ZeroCapacity));
    }

    #[test]
    fn overflow_is_reported_after_all_previously_published_events() {
        let (mut producer, mut consumer) = spsc_input_queue(2).unwrap();
        assert_eq!(producer.try_publish(event(1)), PublishOutcome::Published);
        assert_eq!(producer.try_publish(event(2)), PublishOutcome::Published);
        assert_eq!(producer.try_publish(event(3)), PublishOutcome::OverflowSignaled);
        assert!(producer.is_stopped());
        assert_eq!(producer.try_publish(event(4)), PublishOutcome::AlreadyStopped);

        assert_eq!(sequence(consumer.try_pop().unwrap()), 1);
        assert_eq!(sequence(consumer.try_pop().unwrap()), 2);
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::BackendError { .. })));
        assert!(consumer.try_pop().is_none());
    }

    #[test]
    fn backend_error_uses_reserved_slot_even_when_normal_queue_is_full() {
        let (mut producer, mut consumer) = spsc_input_queue(2).unwrap();
        assert_eq!(producer.try_publish(event(1)), PublishOutcome::Published);
        assert_eq!(producer.try_publish(event(2)), PublishOutcome::Published);
        assert!(producer.fail_backend("backend disconnected"));
        assert!(!producer.fail_backend("duplicate error"));

        assert_eq!(sequence(consumer.try_pop().unwrap()), 1);
        assert_eq!(sequence(consumer.try_pop().unwrap()), 2);
        assert!(matches!(
            consumer.try_pop(),
            Some(AdapterEvent::BackendError { message }) if message == "backend disconnected"
        ));
        assert!(consumer.try_pop().is_none());
    }

    #[test]
    fn producer_and_consumer_preserve_fifo_across_threads() {
        const COUNT: u64 = 20_000;
        let (mut producer, mut consumer) = spsc_input_queue(COUNT as usize).unwrap();
        let writer = thread::spawn(move || {
            for n in 0..COUNT {
                assert_eq!(producer.try_publish(event(n)), PublishOutcome::Published);
            }
        });

        for expected in 0..COUNT {
            loop {
                if let Some(actual) = consumer.try_pop() {
                    assert_eq!(sequence(actual), expected);
                    break;
                }
                thread::yield_now();
            }
        }
        writer.join().unwrap();
        assert!(consumer.is_empty());
    }
}
