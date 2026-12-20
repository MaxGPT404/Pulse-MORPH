//! Потокобезопасный SPSC-транспорт событий ввода.
//!
//! Это изолированный host-прототип транспорта. Он не создаёт worker thread,
//! не выбирает Linux API и пока не реализует handshake восстановления.
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::Duration;
use crate::input_adapter::{AdapterEvent, MAX_CONTROL_ID_BYTES, MAX_DEVICE_NAME_BYTES, MAX_ERROR_MESSAGE_BYTES, MAX_SNAPSHOT_CONTROLS};

const EMERGENCY_CAPACITY: usize = 1;
const MAX_EVENT_CAPACITY: usize = 256;

/// Результат неблокирующей публикации обычного события.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PublishOutcome {
    Published,
    /// Обычная очередь была заполнена; producer остановлен, BackendError помещён
    /// в зарезервированную ячейку той же FIFO-очереди.
    OverflowSignaled,
    /// После терминальной ошибки обычная публикация запрещена.
    AlreadyStopped,
    InvalidEvent,
}

/// Ошибка конфигурации транспорта.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransportConfigError {
    ZeroCapacity,
    CapacityExceedsLimit,
}

/// Единственный producer. Экземпляр должен принадлежать одному worker thread.
pub struct SpscInputProducer {
    events: Producer<AdapterEvent>,
    stopped: bool,
    shutdown_requested: Arc<AtomicBool>,
    sessions: HashMap<crate::input_adapter::DeviceId, ProducerSession>,
    highest_device_id: Option<crate::input_adapter::DeviceId>,
}

#[derive(Clone, Copy, Debug)]
struct ProducerSession {
    awaiting_snapshot: bool,
    last_timestamp: Option<Duration>,
}

#[derive(Clone, Copy, Debug)]
enum ProducerTransition {
    Connect(crate::input_adapter::DeviceId),
    Snapshot(crate::input_adapter::DeviceId, Duration),
    Input(crate::input_adapter::DeviceId, Duration),
    End(crate::input_adapter::DeviceId),
    None,
}

/// Единственный consumer. Его методы не ожидают появления событий.
pub struct SpscInputConsumer {
    events: Consumer<AdapterEvent>,
    shutdown_requested: Arc<AtomicBool>,
}

/// Создаёт одну SPSC-очередь с отдельной зарезервированной ячейкой для BackendError.
pub fn spsc_input_queue(
    capacity: usize,
) -> Result<(SpscInputProducer, SpscInputConsumer), TransportConfigError> {
    if capacity == 0 {
        return Err(TransportConfigError::ZeroCapacity);
    }
    if capacity > MAX_EVENT_CAPACITY {
        return Err(TransportConfigError::CapacityExceedsLimit);
    }
    // Одна физическая очередь сохраняет общий FIFO-порядок обычных событий и ошибки.
    let (events_tx, events_rx) = RingBuffer::new(capacity + EMERGENCY_CAPACITY);
    let shutdown_requested = Arc::new(AtomicBool::new(false));
    Ok((
        SpscInputProducer {
            events: events_tx,
            stopped: false,
            shutdown_requested: Arc::clone(&shutdown_requested),
            sessions: HashMap::new(),
            highest_device_id: None,
        },
        SpscInputConsumer {
            events: events_rx,
            shutdown_requested,
        },
    ))
}

impl SpscInputProducer {
    /// Публикует событие без ожидания. При переполнении переводит транспорт
    /// в терминальное состояние и резервирует ровно один BackendError.
    pub fn try_publish(&mut self, event: AdapterEvent) -> PublishOutcome {
        if self.stopped {
            return PublishOutcome::AlreadyStopped;
        }
        if matches!(event, AdapterEvent::BackendError { .. } | AdapterEvent::BackendRecovered)
            || !event_within_payload_limits(&event)
            || !self.lifecycle_allows(&event)
        {
            return PublishOutcome::InvalidEvent;
        }
        // Последняя ячейка зарезервирована исключительно для BackendError.
        // Consumer может только освободить место, поэтому slots() > 1
        // гарантирует возможность обычной публикации.
        if self.events.slots() <= EMERGENCY_CAPACITY {
            self.stopped = true;
            self.publish_emergency_error("input event transport overflow".to_owned());
            return PublishOutcome::OverflowSignaled;
        }
        let transition = Self::transition_for(&event);
        match self.events.push(event) {
            Ok(()) => {
                self.apply_transition(transition);
                PublishOutcome::Published
            }
            Err(_) => {
                self.stopped = true;
                self.sessions.clear();
                self.publish_emergency_error("input event transport overflow".to_owned());
                PublishOutcome::OverflowSignaled
            }
        }
    }

    /// Проверяет порядок lifecycle и временные отметки до помещения события в FIFO.
    fn lifecycle_allows(&self, event: &AdapterEvent) -> bool {
        use crate::input_adapter::AdapterEvent as Event;
        match event {
            Event::DeviceConnected(device) => {
                device.id.0 != 0
                    && !self.sessions.contains_key(&device.id)
                    && self.highest_device_id.is_none_or(|last| device.id.0 > last.0)
            }
            Event::DeviceStateSnapshot { device_id, timestamp, .. } => {
                self.sessions.get(device_id).is_some_and(|session| {
                    session.awaiting_snapshot
                        && session.last_timestamp.is_none_or(|last| *timestamp >= last)
                })
            }
            Event::Input { device_id, timestamp, .. } => {
                self.sessions.get(device_id).is_some_and(|session| {
                    !session.awaiting_snapshot
                        && session.last_timestamp.is_some_and(|last| *timestamp >= last)
                })
            }
            Event::DeviceDisconnected { device_id } | Event::DeviceError { device_id, .. } => {
                self.sessions.contains_key(device_id)
            }
            Event::BackendError { .. } | Event::BackendRecovered => false,
        }
    }

    /// Подготавливает компактное изменение состояния до перемещения события в очередь.
    fn transition_for(event: &AdapterEvent) -> ProducerTransition {
        use crate::input_adapter::AdapterEvent as Event;
        match event {
            Event::DeviceConnected(device) => ProducerTransition::Connect(device.id),
            Event::DeviceStateSnapshot { device_id, timestamp, .. } => {
                ProducerTransition::Snapshot(*device_id, *timestamp)
            }
            Event::Input { device_id, timestamp, .. } => {
                ProducerTransition::Input(*device_id, *timestamp)
            }
            Event::DeviceDisconnected { device_id } | Event::DeviceError { device_id, .. } => {
                ProducerTransition::End(*device_id)
            }
            Event::BackendError { .. } | Event::BackendRecovered => ProducerTransition::None,
        }
    }

    /// Применяет изменение состояния только после успешной публикации.
    fn apply_transition(&mut self, transition: ProducerTransition) {
        match transition {
            ProducerTransition::Connect(device_id) => {
                self.highest_device_id = Some(device_id);
                self.sessions.insert(device_id, ProducerSession {
                    awaiting_snapshot: true,
                    last_timestamp: None,
                });
            }
            ProducerTransition::Snapshot(device_id, timestamp) => {
                if let Some(session) = self.sessions.get_mut(&device_id) {
                    session.awaiting_snapshot = false;
                    session.last_timestamp = Some(timestamp);
                }
            }
            ProducerTransition::Input(device_id, timestamp) => {
                if let Some(session) = self.sessions.get_mut(&device_id) {
                    session.last_timestamp = Some(timestamp);
                }
            }
            ProducerTransition::End(device_id) => {
                self.sessions.remove(&device_id);
            }
            ProducerTransition::None => {}
        }
    }

    /// Завершает текущую генерацию событий терминальной ошибкой backend.
    /// Возвращает false, если producer уже остановлен.
    pub fn fail_backend(&mut self, message: impl Into<String>) -> bool {
        if self.stopped {
            return false;
        }
        self.stopped = true;
        self.sessions.clear();
        self.publish_emergency_error(bound_message(message.into()));
        true
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Возвращает true после запроса consumer на штатную остановку worker.
    pub fn shutdown_requested(&self) -> bool {
        self.shutdown_requested.load(Ordering::Acquire)
    }

    /// Возвращает true после закрытия consumer endpoint со стороны runtime.
    pub fn consumer_abandoned(&self) -> bool {
        self.events.is_abandoned()
    }

    fn publish_emergency_error(&mut self, message: String) {
        // Последняя ячейка той же очереди заранее зарезервирована для ошибки.
        let result = self.events.push(AdapterEvent::BackendError { message });
        debug_assert!(result.is_ok(), "аварийный слот SPSC должен быть свободен");
    }
}

impl crate::input_adapter::InputAdapter for SpscInputConsumer {
    fn poll_event(&mut self) -> Option<AdapterEvent> {
        self.try_pop()
    }

    /// InputRuntime не владеет worker thread: shutdown только сигнализирует
    /// producer о необходимости остановиться и освободить native handles.
    fn shutdown(&mut self) {
        self.request_shutdown();
    }
}

impl SpscInputConsumer {
    /// Возвращает самое старое событие в общей FIFO-очереди.
    /// BackendError следует за всеми событиями, опубликованными до отказа.
    pub fn try_pop(&mut self) -> Option<AdapterEvent> {
        self.events.pop().ok()
    }

    pub fn is_empty(&mut self) -> bool {
        self.events.is_empty()
    }

    /// Запрашивает остановку worker; native handles освобождает сам worker.
    pub fn request_shutdown(&self) {
        self.shutdown_requested.store(true, Ordering::Release);
    }

    /// Возвращает true после закрытия producer endpoint со стороны worker.
    pub fn producer_abandoned(&self) -> bool {
        self.events.is_abandoned()
    }
}

fn bounded_string(value: &String, max_bytes: usize) -> bool {
    value.len() <= max_bytes && value.capacity() <= max_bytes
}

fn valid_control_value(value: &crate::input_adapter::InputValue) -> bool {
    match value {
        crate::input_adapter::InputValue::Button { input_id, .. } => {
            !input_id.trim().is_empty() && bounded_string(input_id, MAX_CONTROL_ID_BYTES)
        }
        crate::input_adapter::InputValue::Axis { axis_id, value } => {
            !axis_id.trim().is_empty()
                && bounded_string(axis_id, MAX_CONTROL_ID_BYTES)
                && value.is_finite()
                && (-1.0..=1.0).contains(value)
        }
        crate::input_adapter::InputValue::Trigger { trigger_id, value } => {
            !trigger_id.trim().is_empty()
                && bounded_string(trigger_id, MAX_CONTROL_ID_BYTES)
                && value.is_finite()
                && (0.0..=1.0).contains(value)
        }
    }
}

fn valid_snapshot(values: &[crate::input_adapter::InputValue]) -> bool {
    let mut seen = HashSet::with_capacity(values.len());
    values.iter().all(|value| {
        valid_control_value(value)
            && match value {
                crate::input_adapter::InputValue::Button { pressed, .. } => *pressed,
                crate::input_adapter::InputValue::Axis { value, .. }
                | crate::input_adapter::InputValue::Trigger { value, .. } => *value != 0.0,
            }
            && seen.insert(control_key(value))
    })
}

fn control_key(value: &crate::input_adapter::InputValue) -> (u8, &str) {
    match value {
        crate::input_adapter::InputValue::Button { input_id, .. } => (0, input_id),
        crate::input_adapter::InputValue::Axis { axis_id, .. } => (1, axis_id),
        crate::input_adapter::InputValue::Trigger { trigger_id, .. } => (2, trigger_id),
    }
}

fn event_within_payload_limits(event: &AdapterEvent) -> bool {
    match event {
        AdapterEvent::DeviceConnected(device) => {
            !device.name.trim().is_empty() && bounded_string(&device.name, MAX_DEVICE_NAME_BYTES)
        }
        AdapterEvent::DeviceStateSnapshot { values, .. } => {
            values.len() <= MAX_SNAPSHOT_CONTROLS
                && values.capacity() <= MAX_SNAPSHOT_CONTROLS
                && valid_snapshot(values)
        }
        AdapterEvent::Input { value, .. } => valid_control_value(value),
        AdapterEvent::DeviceError { message, .. } => bounded_string(message, MAX_ERROR_MESSAGE_BYTES),
        AdapterEvent::DeviceDisconnected { .. } => true,
        AdapterEvent::BackendError { .. } | AdapterEvent::BackendRecovered => false,
    }
}

fn bound_message(message: String) -> String {
    let mut end = message.len().min(MAX_ERROR_MESSAGE_BYTES);
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    let mut bounded = String::with_capacity(end);
    bounded.push_str(&message[..end]);
    bounded
}

#[cfg(test)]
mod tests {
    use super::{MAX_EVENT_CAPACITY, PublishOutcome, TransportConfigError, spsc_input_queue};
    use crate::input_adapter::{AdapterEvent, DeviceId, InputValue};
    use std::{
        sync::{Arc, atomic::{AtomicU64, Ordering}, mpsc},
        thread,
        time::{Duration, Instant},
    };

    fn event(sequence: u64) -> AdapterEvent {
        event_for(DeviceId(1), sequence)
    }

    fn event_for(device_id: DeviceId, sequence: u64) -> AdapterEvent {
        AdapterEvent::Input {
            device_id,
            timestamp: Duration::from_millis(sequence),
            value: InputValue::Axis { axis_id: "STICK_LEFT_X".into(), value: 0.0 },
        }
    }

    fn event_with_axis(value: f32) -> AdapterEvent {
        AdapterEvent::Input {
            device_id: DeviceId(1),
            timestamp: Duration::ZERO,
            value: InputValue::Axis { axis_id: "STICK_LEFT_X".into(), value },
        }
    }

    fn sequence(event: AdapterEvent) -> u64 {
        match event {
            AdapterEvent::Input { timestamp, .. } => timestamp.as_millis() as u64,
            other => panic!("ожидалось Input, получено {other:?}"),
        }
    }

    fn connect(producer: &mut super::SpscInputProducer, id: u64) {
        use crate::input_adapter::DeviceDescriptor;
        assert_eq!(
            producer.try_publish(AdapterEvent::DeviceConnected(DeviceDescriptor {
                id: DeviceId(id), name: format!("controller-{id}"),
            })),
            PublishOutcome::Published
        );
    }

    fn synchronize(producer: &mut super::SpscInputProducer, id: u64, timestamp: Duration) {
        assert_eq!(
            producer.try_publish(AdapterEvent::DeviceStateSnapshot {
                device_id: DeviceId(id), timestamp, values: vec![],
            }),
            PublishOutcome::Published
        );
    }

    fn start_session(producer: &mut super::SpscInputProducer, id: u64) {
        connect(producer, id);
        synchronize(producer, id, Duration::ZERO);
    }

    #[test]
    fn rejects_zero_capacity() {
        assert_eq!(spsc_input_queue(0).err(), Some(TransportConfigError::ZeroCapacity));
        assert_eq!(
            spsc_input_queue(MAX_EVENT_CAPACITY + 1).err(),
            Some(TransportConfigError::CapacityExceedsLimit)
        );
    }

    #[test]
    fn rejects_terminal_events_and_unbounded_payloads_on_normal_lane() {
        let (mut producer, mut consumer) = spsc_input_queue(4).unwrap();
        assert_eq!(
            producer.try_publish(AdapterEvent::BackendError { message: "wrong lane".into() }),
            PublishOutcome::InvalidEvent
        );
        assert_eq!(producer.try_publish(AdapterEvent::BackendRecovered), PublishOutcome::InvalidEvent);
        let oversized = AdapterEvent::DeviceConnected(crate::input_adapter::DeviceDescriptor {
            id: DeviceId(1), name: "x".repeat(129),
        });
        assert_eq!(producer.try_publish(oversized), PublishOutcome::InvalidEvent);
        connect(&mut producer, 1);
        let oversized_snapshot = AdapterEvent::DeviceStateSnapshot {
            device_id: DeviceId(1),
            timestamp: Duration::ZERO,
            values: Vec::with_capacity(129),
        };
        assert_eq!(producer.try_publish(oversized_snapshot), PublishOutcome::InvalidEvent);
        synchronize(&mut producer, 1, Duration::ZERO);
        assert_eq!(
            producer.try_publish(event_with_axis(f32::NAN)),
            PublishOutcome::InvalidEvent
        );
        assert_eq!(
            producer.try_publish(event_with_axis(1.01)),
            PublishOutcome::InvalidEvent
        );
        assert_eq!(
            producer.try_publish(AdapterEvent::Input {
                device_id: DeviceId(1),
                timestamp: Duration::ZERO,
                value: InputValue::Button { input_id: "  ".into(), pressed: true },
            }),
            PublishOutcome::InvalidEvent
        );
        let mut oversized_capacity = String::with_capacity(4096);
        oversized_capacity.push('A');
        assert_eq!(
            producer.try_publish(AdapterEvent::Input {
                device_id: DeviceId(1),
                timestamp: Duration::ZERO,
                value: InputValue::Button { input_id: oversized_capacity, pressed: true },
            }),
            PublishOutcome::InvalidEvent
        );
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceStateSnapshot { .. })));
        assert!(consumer.try_pop().is_none());
    }

    #[test]
    fn rejects_inactive_duplicate_and_neutral_snapshot_controls() {
        let (mut producer, mut consumer) = spsc_input_queue(8).unwrap();
        connect(&mut producer, 1);
        let snapshot = |values| AdapterEvent::DeviceStateSnapshot {
            device_id: DeviceId(1),
            timestamp: Duration::ZERO,
            values,
        };

        assert_eq!(
            producer.try_publish(snapshot(vec![
                InputValue::Button { input_id: "BTN_A".into(), pressed: false },
            ])),
            PublishOutcome::InvalidEvent
        );
        assert_eq!(
            producer.try_publish(snapshot(vec![
                InputValue::Axis { axis_id: "STICK_X".into(), value: 0.0 },
            ])),
            PublishOutcome::InvalidEvent
        );
        assert_eq!(
            producer.try_publish(snapshot(vec![
                InputValue::Button { input_id: "BTN_A".into(), pressed: true },
                InputValue::Button { input_id: "BTN_A".into(), pressed: true },
            ])),
            PublishOutcome::InvalidEvent
        );
        assert_eq!(
            producer.try_publish(snapshot(vec![
                InputValue::Axis { axis_id: "STICK_X".into(), value: 0.5 },
                InputValue::Axis { axis_id: "STICK_X".into(), value: -0.5 },
            ])),
            PublishOutcome::InvalidEvent
        );
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(consumer.try_pop().is_none());
        assert!(!producer.is_stopped());
    }

    #[test]
    fn overflow_is_reported_after_all_previously_published_events() {
        let (mut producer, mut consumer) = spsc_input_queue(2).unwrap();
        connect(&mut producer, 1);
        synchronize(&mut producer, 1, Duration::ZERO);
        assert_eq!(producer.try_publish(event(1)), PublishOutcome::OverflowSignaled);
        assert!(producer.is_stopped());
        assert_eq!(producer.try_publish(event(4)), PublishOutcome::AlreadyStopped);

        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceStateSnapshot { .. })));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::BackendError { .. })));
        assert!(consumer.try_pop().is_none());
    }

    #[test]
    fn maximum_normal_capacity_keeps_one_reserved_error_slot() {
        let (mut producer, mut consumer) = spsc_input_queue(MAX_EVENT_CAPACITY).unwrap();
        start_session(&mut producer, 1);
        for n in 0..(MAX_EVENT_CAPACITY as u64 - 2) {
            assert_eq!(producer.try_publish(event(n)), PublishOutcome::Published);
        }
        assert_eq!(producer.try_publish(event(MAX_EVENT_CAPACITY as u64)), PublishOutcome::OverflowSignaled);
        assert!(producer.is_stopped());

        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceStateSnapshot { .. })));
        for expected in 0..(MAX_EVENT_CAPACITY as u64 - 2) {
            assert_eq!(sequence(consumer.try_pop().unwrap()), expected);
        }
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::BackendError { .. })));
        assert!(consumer.try_pop().is_none());
    }

    #[test]
    fn backend_error_uses_reserved_slot_even_when_normal_queue_is_full() {
        let (mut producer, mut consumer) = spsc_input_queue(2).unwrap();
        connect(&mut producer, 1);
        synchronize(&mut producer, 1, Duration::ZERO);
        assert!(producer.fail_backend("backend disconnected"));
        assert!(!producer.fail_backend("duplicate error"));

        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceStateSnapshot { .. })));
        assert!(matches!(
            consumer.try_pop(),
            Some(AdapterEvent::BackendError { message }) if message == "backend disconnected"
        ));
        assert!(consumer.try_pop().is_none());
    }

    #[test]
    fn producer_enforces_connect_snapshot_live_and_disconnect_order() {
        let (mut producer, mut consumer) = spsc_input_queue(16).unwrap();
        assert_eq!(producer.try_publish(event(1)), PublishOutcome::InvalidEvent);
        assert_eq!(
            producer.try_publish(AdapterEvent::DeviceStateSnapshot {
                device_id: DeviceId(1), timestamp: Duration::ZERO, values: vec![],
            }),
            PublishOutcome::InvalidEvent
        );

        connect(&mut producer, 1);
        assert_eq!(producer.try_publish(event(1)), PublishOutcome::InvalidEvent);
        synchronize(&mut producer, 1, Duration::from_millis(5));
        assert_eq!(producer.try_publish(event(4)), PublishOutcome::InvalidEvent);
        assert_eq!(producer.try_publish(event(5)), PublishOutcome::Published);

        assert_eq!(
            producer.try_publish(AdapterEvent::DeviceDisconnected { device_id: DeviceId(1) }),
            PublishOutcome::Published
        );
        assert_eq!(producer.try_publish(event(6)), PublishOutcome::InvalidEvent);
        assert_eq!(producer.try_publish(AdapterEvent::DeviceConnected(
            crate::input_adapter::DeviceDescriptor { id: DeviceId(1), name: "reused".into() }
        )), PublishOutcome::InvalidEvent);
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceStateSnapshot { .. })));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::Input { .. })));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceDisconnected { .. })));
    }

    #[test]
    fn device_error_ends_session_and_requires_a_new_device_id() {
        let (mut producer, mut consumer) = spsc_input_queue(8).unwrap();
        start_session(&mut producer, 7);

        assert_eq!(
            producer.try_publish(AdapterEvent::DeviceError {
                device_id: DeviceId(7),
                message: "controller read failed".into(),
            }),
            PublishOutcome::Published
        );
        assert_eq!(producer.try_publish(event_for(DeviceId(7), 1)), PublishOutcome::InvalidEvent);
        assert_eq!(
            producer.try_publish(AdapterEvent::DeviceConnected(
                crate::input_adapter::DeviceDescriptor {
                    id: DeviceId(7),
                    name: "reused".into(),
                }
            )),
            PublishOutcome::InvalidEvent
        );

        connect(&mut producer, 8);
        synchronize(&mut producer, 8, Duration::ZERO);
        assert_eq!(producer.try_publish(event_for(DeviceId(8), 1)), PublishOutcome::Published);

        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceStateSnapshot { .. })));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceError { device_id: DeviceId(7), .. })));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceStateSnapshot { .. })));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::Input { device_id: DeviceId(8), .. })));
        assert!(consumer.try_pop().is_none());
    }

    #[test]
    fn producer_rejects_non_monotonic_timestamps_and_non_increasing_device_ids() {
        let (mut producer, mut consumer) = spsc_input_queue(16).unwrap();
        start_session(&mut producer, 3);
        assert_eq!(producer.try_publish(event_for(DeviceId(3), 10)), PublishOutcome::Published);
        assert_eq!(producer.try_publish(event_for(DeviceId(3), 9)), PublishOutcome::InvalidEvent);
        assert_eq!(producer.try_publish(AdapterEvent::DeviceConnected(
            crate::input_adapter::DeviceDescriptor { id: DeviceId(2), name: "older".into() }
        )), PublishOutcome::InvalidEvent);
        assert_eq!(producer.try_publish(AdapterEvent::DeviceConnected(
            crate::input_adapter::DeviceDescriptor { id: DeviceId(4), name: "newer".into() }
        )), PublishOutcome::Published);
        assert_eq!(producer.try_publish(AdapterEvent::DeviceStateSnapshot {
            device_id: DeviceId(4), timestamp: Duration::from_millis(2), values: vec![],
        }), PublishOutcome::Published);
        assert_eq!(producer.try_publish(AdapterEvent::Input {
            device_id: DeviceId(4), timestamp: Duration::from_millis(1),
            value: InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        }), PublishOutcome::InvalidEvent);
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
    }

    #[test]
    fn terminal_error_message_is_bounded_without_breaking_utf8() {
        let (mut producer, mut consumer) = spsc_input_queue(2).unwrap();
        assert!(producer.fail_backend("я".repeat(200)));
        match consumer.try_pop().unwrap() {
            AdapterEvent::BackendError { message } => {
                assert!(message.len() <= 256);
                assert!(message.is_char_boundary(message.len()));
            }
            other => panic!("ожидался BackendError, получено {other:?}"),
        }
    }

    #[test]
    fn shutdown_request_is_visible_across_threads() {
        let (producer, consumer) = spsc_input_queue(2).unwrap();
        let (tx, rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(2);
            while !producer.shutdown_requested() && Instant::now() < deadline {
                thread::yield_now();
            }
            tx.send(producer.shutdown_requested()).unwrap();
        });

        consumer.request_shutdown();
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), true);
        worker.join().unwrap();
    }

    #[test]
    fn endpoint_abandonment_is_detected_across_threads() {
        let (producer, consumer) = spsc_input_queue(2).unwrap();
        let worker = thread::spawn(move || {
            drop(consumer);
        });
        worker.join().unwrap();
        assert!(producer.consumer_abandoned());

        let (producer, consumer) = spsc_input_queue(2).unwrap();
        let worker = thread::spawn(move || {
            drop(producer);
        });
        worker.join().unwrap();
        assert!(consumer.producer_abandoned());
    }

    #[test]
    fn concurrent_overflow_keeps_error_after_all_queued_events() {
        let (mut producer, mut consumer) = spsc_input_queue(8).unwrap();
        start_session(&mut producer, 1);
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceStateSnapshot { .. })));

        let (ready_tx, ready_rx) = mpsc::channel();
        let writer = thread::spawn(move || {
            for n in 0..8 {
                assert_eq!(producer.try_publish(event(n)), PublishOutcome::Published);
            }
            let overflow = producer.try_publish(event(8));
            ready_tx.send((overflow, producer.is_stopped())).unwrap();
        });

        let (outcome, stopped) = ready_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(outcome, PublishOutcome::OverflowSignaled);
        assert!(stopped);
        writer.join().unwrap();

        for expected in 0..8 {
            assert_eq!(sequence(consumer.try_pop().unwrap()), expected);
        }
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::BackendError { .. })));
        assert!(consumer.try_pop().is_none());
    }

    #[test]
    fn producer_and_consumer_preserve_fifo_under_sustained_concurrent_load() {
        const COUNT: u64 = 20_000;
        const MAX_IN_FLIGHT: u64 = 128;
        let (mut producer, mut consumer) = spsc_input_queue(MAX_EVENT_CAPACITY).unwrap();
        start_session(&mut producer, 1);
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(consumer.try_pop(), Some(AdapterEvent::DeviceStateSnapshot { .. })));

        // Ограничиваем число неподтверждённых событий: тест проверяет длительную
        // конкурентную работу, но не превращает штатный overflow в случайность.
        let consumed = Arc::new(AtomicU64::new(0));
        let producer_ack = Arc::clone(&consumed);
        let writer = thread::spawn(move || {
            for n in 0..COUNT {
                while n.saturating_sub(producer_ack.load(Ordering::Acquire)) >= MAX_IN_FLIGHT {
                    thread::yield_now();
                }
                assert_eq!(producer.try_publish(event(n)), PublishOutcome::Published);
            }
        });

        for expected in 0..COUNT {
            loop {
                if let Some(actual) = consumer.try_pop() {
                    assert_eq!(sequence(actual), expected);
                    consumed.store(expected + 1, Ordering::Release);
                    break;
                }
                thread::yield_now();
            }
        }
        writer.join().unwrap();
        assert!(consumer.is_empty());
    }
}
