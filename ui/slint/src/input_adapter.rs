//! Platform-neutral contract and deterministic fake for input backends.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};
use crate::input_mapping::NormalizedInputEvent;

/// Monotonically increasing identifier for one connection session. IDs are never reused.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct DeviceId(pub u64);

/// Allocates process-local session IDs that remain monotonic across backend restarts
/// when the allocator is owned by the runtime and shared with replacement backends.
/// Allocate and publish IDs from one logical producer so publication order matches ID order.
#[derive(Clone, Debug)]
pub struct DeviceIdAllocator {
    next_id: Arc<AtomicU64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceIdAllocationError {
    Exhausted,
}

impl Default for DeviceIdAllocator {
    fn default() -> Self {
        Self { next_id: Arc::new(AtomicU64::new(1)) }
    }
}

impl DeviceIdAllocator {
    /// Return the next ID. Zero is reserved as the exhausted sentinel; IDs never wrap.
    pub fn allocate(&self) -> Result<DeviceId, DeviceIdAllocationError> {
        self.next_id.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
            if next == 0 {
                None
            } else if next == u64::MAX {
                Some(0)
            } else {
                Some(next + 1)
            }
        }).map(DeviceId).map_err(|_| DeviceIdAllocationError::Exhausted)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeviceDescriptor {
    pub id: DeviceId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum InputValue {
    Button { input_id: String, pressed: bool },
    Axis { axis_id: String, value: f32 },
    Trigger { trigger_id: String, value: f32 },
}

#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)] // DeviceError и BackendError являются частью контракта для будущего Linux backend.
pub enum AdapterEvent {
    DeviceConnected(DeviceDescriptor),
    DeviceStateSnapshot { device_id: DeviceId, timestamp: Duration, values: Vec<InputValue> },
    Input {
        device_id: DeviceId,
        timestamp: Duration,
        value: InputValue,
    },
    DeviceDisconnected { device_id: DeviceId },
    DeviceError { device_id: DeviceId, message: String },
    BackendError { message: String },
    BackendRecovered,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterError {
    AlreadyShutdown,
    DeviceNotConnected,
    DeviceAlreadyConnected,
    DeviceIdAlreadyUsed,
    InvalidInput,
    InvalidSnapshot,
    NonMonotonicTimestamp,
    BackendUnavailable,
    BackendAlreadyAvailable,
    QueueOverflow,
    InvalidDescriptor,
}

/// Borrow an adapter input as a normalized event without copying its source identifier.
impl AdapterEvent {
    pub fn normalized_input(&self) -> Option<(DeviceId, Duration, NormalizedInputEvent<'_>)> {
        match self {
            AdapterEvent::Input { device_id, timestamp, value } => {
                let normalized = match value {
                    InputValue::Button { input_id, pressed } => NormalizedInputEvent::Button { input_id, pressed: *pressed },
                    InputValue::Axis { axis_id, value } => NormalizedInputEvent::Axis { axis_id, value: *value },
                    InputValue::Trigger { trigger_id, value } => NormalizedInputEvent::Trigger { trigger_id, value: *value },
                };
                Some((*device_id, *timestamp, normalized))
            }
            _ => None,
        }
    }
}

/// Common lifecycle expected from a concrete OS-specific input backend.
///
/// Queue contract: `poll_event` is non-blocking and removes at most the oldest
/// available event. `None` means only that the queue is empty at this instant;
/// it does not mean that the backend disconnected or shut down. Implementations
/// preserve per-device order and lifecycle barriers. Queue capacity, overflow
/// handling and analog coalescing follow "Контракт очереди событий ввода MORPH.md".
/// The adapter has one logical consumer; backend worker threads must transfer
/// ownership through a synchronized queue and must never call runtime sinks.
pub trait InputAdapter {
    fn poll_event(&mut self) -> Option<AdapterEvent>;
    fn shutdown(&mut self);
    fn queue_diagnostics(&self) -> Option<InputQueueDiagnostics> { None }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct InputQueueDiagnostics {
    pub depth: usize,
    pub capacity: usize,
    pub high_water_mark: usize,
    pub coalesced_events: u64,
    pub overflow_count: u64,
    pub rejected_events: u64,
}

const INPUT_QUEUE_CAPACITY: usize = 256;
pub(crate) const MAX_DEVICE_NAME_BYTES: usize = 128;
pub(crate) const MAX_CONTROL_ID_BYTES: usize = 64;
pub(crate) const MAX_ERROR_MESSAGE_BYTES: usize = 256;
pub(crate) const MAX_SNAPSHOT_CONTROLS: usize = 128;

#[derive(Default)]
struct BoundedEventQueue {
    events: VecDeque<AdapterEvent>,
    high_water_mark: usize,
    coalesced_events: u64,
    overflow_count: u64,
    rejected_events: u64,
    overflow_error_queued: bool,
}

impl BoundedEventQueue {
    fn push(&mut self, event: AdapterEvent) -> bool {
        if self.overflow_error_queued {
            self.rejected_events = self.rejected_events.saturating_add(1);
            return false;
        }
        if let Some(last) = self.events.back_mut() {
            if same_analog_control(last, &event) {
                *last = event;
                self.coalesced_events = self.coalesced_events.saturating_add(1);
                return true;
            }
        }
        if self.events.len() >= INPUT_QUEUE_CAPACITY {
            self.overflow_count = self.overflow_count.saturating_add(1);
            self.rejected_events = self.rejected_events.saturating_add(1);
            self.overflow_error_queued = true;
            self.events.push_back(AdapterEvent::BackendError {
                message: "input event queue overflow".into(),
            });
            self.high_water_mark = self.high_water_mark.max(self.events.len());
            return false;
        }
        self.events.push_back(event);
        self.high_water_mark = self.high_water_mark.max(self.events.len());
        true
    }

    fn pop(&mut self) -> Option<AdapterEvent> {
        let event = self.events.pop_front();
        if matches!(&event, Some(AdapterEvent::BackendError { message }) if message == "input event queue overflow") {
            self.overflow_error_queued = false;
        }
        event
    }

    fn clear(&mut self) {
        self.events.clear();
        self.overflow_error_queued = false;
    }

    fn diagnostics(&self) -> InputQueueDiagnostics {
        InputQueueDiagnostics {
            depth: self.events.len(),
            capacity: INPUT_QUEUE_CAPACITY,
            high_water_mark: self.high_water_mark,
            coalesced_events: self.coalesced_events,
            overflow_count: self.overflow_count,
            rejected_events: self.rejected_events,
        }
    }
}

fn same_analog_control(left: &AdapterEvent, right: &AdapterEvent) -> bool {
    match (left, right) {
        (
            AdapterEvent::Input { device_id: left_device, value: left_value, .. },
            AdapterEvent::Input { device_id: right_device, value: right_value, .. },
        ) if left_device == right_device => match (left_value, right_value) {
            (InputValue::Axis { axis_id: a, .. }, InputValue::Axis { axis_id: b, .. }) => a == b,
            (InputValue::Trigger { trigger_id: a, .. }, InputValue::Trigger { trigger_id: b, .. }) => a == b,
            _ => false,
        },
        _ => false,
    }
}



/// Deterministic test adapter. It simulates lifecycle and validation without hardware.
pub struct FakeInputAdapter {
    connected: HashSet<DeviceId>,
    last_issued_device_id: Option<DeviceId>,
    active_inputs: HashMap<DeviceId, HashMap<String, InputValue>>,
    last_timestamp: std::collections::HashMap<DeviceId, Duration>,
    events: BoundedEventQueue,
    shutdown: bool,
    backend_available: bool,
}

impl Default for FakeInputAdapter {
    fn default() -> Self {
        Self {
            connected: HashSet::new(),
            last_issued_device_id: None,
            active_inputs: HashMap::new(),
            last_timestamp: HashMap::new(),
            events: BoundedEventQueue::default(),
            shutdown: false,
            backend_available: true,
        }
    }
}

impl FakeInputAdapter {
    pub fn connect(&mut self, descriptor: DeviceDescriptor) -> Result<(), AdapterError> {
        self.connect_with_snapshot(descriptor, Duration::ZERO, Vec::new())
    }

    /// Connect a device and publish its initial active controls before live input.
    /// Invalid snapshots are rejected before the session or queue is modified.
    pub fn connect_with_snapshot(
        &mut self,
        descriptor: DeviceDescriptor,
        timestamp: Duration,
        values: Vec<InputValue>,
    ) -> Result<(), AdapterError> {
        self.ensure_running()?;
        self.ensure_backend()?;
        if descriptor.name.trim().is_empty() || descriptor.name.len() > MAX_DEVICE_NAME_BYTES {
            return Err(AdapterError::InvalidDescriptor);
        }
        if self.connected.contains(&descriptor.id) {
            return Err(AdapterError::DeviceAlreadyConnected);
        }
        if self.last_issued_device_id.is_some_and(|last| descriptor.id.0 <= last.0) {
            return Err(AdapterError::DeviceIdAlreadyUsed);
        }
        if !valid_snapshot(&values) {
            return Err(AdapterError::InvalidSnapshot);
        }

        let device_id = descriptor.id;
        let mut active = HashMap::new();
        for value in &values {
            active.insert(input_key(value), value.clone());
        }
        self.last_issued_device_id = Some(device_id);
        self.connected.insert(device_id);
        self.active_inputs.insert(device_id, active);
        self.last_timestamp.insert(device_id, timestamp);
        if !self.push_event(AdapterEvent::DeviceConnected(descriptor)) {
            return Err(AdapterError::QueueOverflow);
        }
        if !self.push_event(AdapterEvent::DeviceStateSnapshot { device_id, timestamp, values }) {
            return Err(AdapterError::QueueOverflow);
        }
        Ok(())
    }

    pub fn input(
        &mut self,
        device_id: DeviceId,
        timestamp: Duration,
        value: InputValue,
    ) -> Result<(), AdapterError> {
        self.ensure_running()?;
        self.ensure_backend()?;
        if !self.connected.contains(&device_id) {
            return Err(AdapterError::DeviceNotConnected);
        }
        if !valid_input(&value) {
            return Err(AdapterError::InvalidInput);
        }
        if self.last_timestamp.get(&device_id).is_some_and(|last| timestamp < *last) {
            return Err(AdapterError::NonMonotonicTimestamp);
        }
        self.last_timestamp.insert(device_id, timestamp);
        let active = self.active_inputs.entry(device_id).or_default();
        let key = input_key(&value);
        let is_active = match &value {
            InputValue::Button { pressed, .. } => *pressed,
            InputValue::Axis { value, .. } | InputValue::Trigger { value, .. } => *value != 0.0,
        };
        if is_active { active.insert(key, value.clone()); } else { active.remove(&key); }
        if !self.push_event(AdapterEvent::Input { device_id, timestamp, value }) { return Err(AdapterError::QueueOverflow); }
        Ok(())
    }

    pub fn disconnect(&mut self, device_id: DeviceId) -> Result<(), AdapterError> {
        self.ensure_running()?;
        if !self.connected.remove(&device_id) {
            return Err(AdapterError::DeviceNotConnected);
        }
        let timestamp = self.last_timestamp.get(&device_id).copied().unwrap_or(Duration::ZERO);
        if let Some(active) = self.active_inputs.remove(&device_id) {
            for (_, value) in active {
                let released = released_value(value);
                if !self.push_event(AdapterEvent::Input { device_id, timestamp, value: released }) {
                    return Err(AdapterError::QueueOverflow);
                }
            }
        }
        if !self.push_event(AdapterEvent::DeviceDisconnected { device_id }) {
            return Err(AdapterError::QueueOverflow);
        }
        self.last_timestamp.remove(&device_id);
        Ok(())
    }

    /// End a device session after an unrecoverable device-specific error.
    /// Active controls are reset before the error event, just as on disconnect.
    pub fn fail_device(&mut self, device_id: DeviceId, message: String) -> Result<(), AdapterError> {
        self.ensure_running()?;
        if !self.connected.remove(&device_id) {
            return Err(AdapterError::DeviceNotConnected);
        }
        let timestamp = self.last_timestamp.get(&device_id).copied().unwrap_or(Duration::ZERO);
        if let Some(active) = self.active_inputs.remove(&device_id) {
            for (_, value) in active {
                let released = released_value(value);
                if !self.push_event(AdapterEvent::Input { device_id, timestamp, value: released }) {
                    return Err(AdapterError::QueueOverflow);
                }
            }
        }
        if !self.push_event(AdapterEvent::DeviceError { device_id, message: bounded_message(message) }) {
            return Err(AdapterError::QueueOverflow);
        }
        self.last_timestamp.remove(&device_id);
        Ok(())
    }

    fn push_event(&mut self, event: AdapterEvent) -> bool {
        let accepted = self.events.push(event);
        if !accepted {
            self.backend_available = false;
            self.connected.clear();
            self.active_inputs.clear();
            self.last_timestamp.clear();
        }
        accepted
    }

    fn ensure_running(&self) -> Result<(), AdapterError> {
        if self.shutdown { Err(AdapterError::AlreadyShutdown) } else { Ok(()) }
    }
    /// Simulate a backend-wide failure, resetting every active control before invalidating sessions.
    pub fn fail_backend(&mut self, message: String) -> Result<(), AdapterError> {
        self.ensure_running()?;
        self.ensure_backend()?;
        let devices: Vec<DeviceId> = self.connected.iter().copied().collect();
        for device_id in devices {
            let timestamp = self.last_timestamp.get(&device_id).copied().unwrap_or(Duration::ZERO);
            if let Some(active) = self.active_inputs.remove(&device_id) {
                for (_, value) in active {
                    let released = released_value(value);
                    if !self.push_event(AdapterEvent::Input { device_id, timestamp, value: released }) {
                        return Err(AdapterError::QueueOverflow);
                    }
                }
            }
        }
        self.connected.clear();
        self.last_timestamp.clear();
        self.backend_available = false;
        if !self.push_event(AdapterEvent::BackendError { message: bounded_message(message) }) {
            return Err(AdapterError::QueueOverflow);
        }
        Ok(())
    }

    /// Mark the backend operational again; devices must reconnect as fresh sessions.
    pub fn recover_backend(&mut self) -> Result<(), AdapterError> {
        self.ensure_running()?;
        if self.backend_available { return Err(AdapterError::BackendAlreadyAvailable); }
        self.backend_available = true;
        if !self.push_event(AdapterEvent::BackendRecovered) { return Err(AdapterError::QueueOverflow); }
        Ok(())
    }

    fn ensure_backend(&self) -> Result<(), AdapterError> {
        if self.backend_available { Ok(()) } else { Err(AdapterError::BackendUnavailable) }
    }

}

impl InputAdapter for FakeInputAdapter {
    fn queue_diagnostics(&self) -> Option<InputQueueDiagnostics> { Some(self.events.diagnostics()) }

    fn poll_event(&mut self) -> Option<AdapterEvent> {
        if self.shutdown { None } else { self.events.pop() }
    }

    fn shutdown(&mut self) {
        self.connected.clear();
        self.active_inputs.clear();
        self.last_timestamp.clear();
        self.events.clear();
        self.shutdown = true;
    }
}

fn released_value(value: InputValue) -> InputValue {
    match value {
        InputValue::Button { input_id, .. } => InputValue::Button { input_id, pressed: false },
        InputValue::Axis { axis_id, .. } => InputValue::Axis { axis_id, value: 0.0 },
        InputValue::Trigger { trigger_id, .. } => InputValue::Trigger { trigger_id, value: 0.0 },
    }
}

fn bounded_message(message: String) -> String {
    if message.len() <= MAX_ERROR_MESSAGE_BYTES { return message; }
    let mut end = MAX_ERROR_MESSAGE_BYTES;
    while !message.is_char_boundary(end) { end -= 1; }
    message[..end].to_owned()
}

fn input_key(value: &InputValue) -> String {
    match value {
        InputValue::Button { input_id, .. } => format!("button:{input_id}"),
        InputValue::Axis { axis_id, .. } => format!("axis:{axis_id}"),
        InputValue::Trigger { trigger_id, .. } => format!("trigger:{trigger_id}"),
    }
}

fn valid_snapshot(values: &[InputValue]) -> bool {
    if values.len() > 128 { return false; }
    let mut seen = HashSet::new();
    values.iter().all(|value| {
        valid_input(value)
            && match value {
                InputValue::Button { pressed, .. } => *pressed,
                InputValue::Axis { value, .. } | InputValue::Trigger { value, .. } => *value != 0.0,
            }
            && seen.insert(input_key(value))
    })
}

fn valid_input(value: &InputValue) -> bool {
    match value {
        InputValue::Button { input_id, .. } => !input_id.trim().is_empty() && input_id.len() <= MAX_CONTROL_ID_BYTES,
        InputValue::Axis { axis_id, value } => {
            !axis_id.trim().is_empty() && axis_id.len() <= MAX_CONTROL_ID_BYTES && value.is_finite() && (-1.0..=1.0).contains(value)
        }
        InputValue::Trigger { trigger_id, value } => {
            !trigger_id.trim().is_empty() && trigger_id.len() <= MAX_CONTROL_ID_BYTES && value.is_finite() && (0.0..=1.0).contains(value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AdapterError, AdapterEvent, DeviceDescriptor, DeviceId, FakeInputAdapter, InputAdapter,
        InputValue,
    };
    use std::time::Duration;

    fn device() -> DeviceDescriptor {
        DeviceDescriptor { id: DeviceId(7), name: "test-controller".into() }
    }

    #[test]
    fn device_id_allocator_is_shared_across_clones() {
        let allocator = super::DeviceIdAllocator::default();
        assert_eq!(allocator.allocate(), Ok(DeviceId(1)));
        assert_eq!(allocator.clone().allocate(), Ok(DeviceId(2)));
        assert_eq!(allocator.allocate(), Ok(DeviceId(3)));
    }

    #[test]
    fn device_id_allocator_is_unique_under_concurrent_use() {
        let allocator = super::DeviceIdAllocator::default();
        let workers: Vec<_> = (0..8).map(|_| {
            let allocator = allocator.clone();
            std::thread::spawn(move || {
                (0..100).map(|_| allocator.allocate().unwrap().0).collect::<Vec<_>>()
            })
        }).collect();
        let mut ids: Vec<u64> = workers.into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, (1..=800).collect::<Vec<_>>());
    }

    #[test]
    fn device_id_allocator_fails_closed_instead_of_wrapping() {
        let allocator = super::DeviceIdAllocator {
            next_id: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX)),
        };
        assert_eq!(allocator.allocate(), Ok(DeviceId(u64::MAX)));
        assert_eq!(allocator.allocate(), Err(super::DeviceIdAllocationError::Exhausted));
        assert_eq!(allocator.allocate(), Err(super::DeviceIdAllocationError::Exhausted));
    }


    #[test]
    fn connect_precedes_input_and_disconnect_ends_session() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.input(
            DeviceId(7), Duration::from_millis(10),
            InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        ).unwrap();
        adapter.disconnect(DeviceId(7)).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceStateSnapshot { values, .. }) if values.is_empty()));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { value: InputValue::Button { pressed: true, .. }, .. })));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { value: InputValue::Button { pressed: false, .. }, .. })));
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::DeviceDisconnected { device_id: DeviceId(7) }));
        assert_eq!(adapter.input(
            DeviceId(7), Duration::from_millis(20),
            InputValue::Button { input_id: "BTN_A".into(), pressed: false },
        ), Err(AdapterError::DeviceNotConnected));
    }

    #[test]
    fn connect_snapshot_is_validated_before_session_publication() {
        let mut adapter = FakeInputAdapter::default();
        let invalid = vec![InputValue::Button { input_id: "BTN_A".into(), pressed: false }];
        assert_eq!(adapter.connect_with_snapshot(device(), Duration::ZERO, invalid), Err(AdapterError::InvalidSnapshot));
        assert_eq!(adapter.poll_event(), None);

        adapter.connect_with_snapshot(
            device(), Duration::from_millis(10),
            vec![InputValue::Button { input_id: "BTN_A".into(), pressed: true }],
        ).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceStateSnapshot { timestamp, values, .. })
            if timestamp == Duration::from_millis(10) && values.len() == 1));
        assert_eq!(adapter.input(
            DeviceId(7), Duration::from_millis(9),
            InputValue::Button { input_id: "BTN_A".into(), pressed: false },
        ), Err(AdapterError::NonMonotonicTimestamp));
        adapter.disconnect(DeviceId(7)).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { value: InputValue::Button { pressed: false, .. }, .. })));
    }

    #[test]
    fn connect_snapshot_rejects_duplicate_and_oversized_controls() {
        let mut adapter = FakeInputAdapter::default();
        let duplicate = vec![
            InputValue::Axis { axis_id: "LX".into(), value: 0.2 },
            InputValue::Axis { axis_id: "LX".into(), value: 0.4 },
        ];
        assert_eq!(adapter.connect_with_snapshot(device(), Duration::ZERO, duplicate), Err(AdapterError::InvalidSnapshot));
        let oversized = (0..129).map(|n| InputValue::Button {
            input_id: format!("B{n}"), pressed: true,
        }).collect();
        assert_eq!(adapter.connect_with_snapshot(device(), Duration::ZERO, oversized), Err(AdapterError::InvalidSnapshot));
        assert_eq!(adapter.poll_event(), None);
    }

    #[test]
    fn connect_snapshot_rejects_all_invalid_active_values() {
        let invalid_snapshots = vec![
            vec![InputValue::Button { input_id: "BTN_A".into(), pressed: false }],
            vec![InputValue::Axis { axis_id: "LX".into(), value: 0.0 }],
            vec![InputValue::Axis { axis_id: "LX".into(), value: f32::NAN }],
            vec![InputValue::Axis { axis_id: "LX".into(), value: f32::INFINITY }],
            vec![InputValue::Axis { axis_id: "LX".into(), value: 1.01 }],
            vec![InputValue::Trigger { trigger_id: "LT".into(), value: 0.0 }],
            vec![InputValue::Trigger { trigger_id: "LT".into(), value: -0.01 }],
            vec![InputValue::Trigger { trigger_id: "LT".into(), value: f32::NAN }],
            vec![InputValue::Button { input_id: " ".into(), pressed: true }],
            vec![InputValue::Axis { axis_id: "x".repeat(65), value: 0.5 }],
        ];
        for values in invalid_snapshots {
            let mut adapter = FakeInputAdapter::default();
            assert_eq!(adapter.connect_with_snapshot(device(), Duration::ZERO, values), Err(AdapterError::InvalidSnapshot));
            assert_eq!(adapter.poll_event(), None);
            assert_eq!(adapter.queue_diagnostics().unwrap().depth, 0);
        }
    }

    #[test]
    fn connect_snapshot_accepts_the_exact_control_limit() {
        let mut adapter = FakeInputAdapter::default();
        let values = (0..128).map(|n| InputValue::Button {
            input_id: format!("BTN_{n}"), pressed: true,
        }).collect();
        adapter.connect_with_snapshot(device(), Duration::from_millis(4), values).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceStateSnapshot { values, .. }) if values.len() == 128));
    }

    #[test]
    fn rejects_invalid_values_and_non_monotonic_timestamps() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        assert_eq!(adapter.input(
            DeviceId(7), Duration::from_millis(1),
            InputValue::Axis { axis_id: "LX".into(), value: f32::NAN },
        ), Err(AdapterError::InvalidInput));
        adapter.input(
            DeviceId(7), Duration::from_millis(10),
            InputValue::Axis { axis_id: "LX".into(), value: 0.5 },
        ).unwrap();
        assert_eq!(adapter.input(
            DeviceId(7), Duration::from_millis(9),
            InputValue::Axis { axis_id: "LX".into(), value: 0.4 },
        ), Err(AdapterError::NonMonotonicTimestamp));
    }

    #[test]
    fn reconnect_requires_a_new_device_id_for_the_new_session() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        assert_eq!(adapter.connect(device()), Err(AdapterError::DeviceAlreadyConnected));
        adapter.input(
            DeviceId(7), Duration::from_secs(5),
            InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        ).unwrap();
        adapter.disconnect(DeviceId(7)).unwrap();
        assert_eq!(adapter.connect(device()), Err(AdapterError::DeviceIdAlreadyUsed));

        let next_session = DeviceDescriptor { id: DeviceId(8), name: "test-controller".into() };
        adapter.connect(next_session).unwrap();
        assert!(adapter.input(
            DeviceId(8), Duration::from_millis(1),
            InputValue::Button { input_id: "BTN_A".into(), pressed: false },
        ).is_ok());
    }

    #[test]
    fn adapter_inputs_convert_to_normalized_events_without_losing_values() {
        let events = [
            AdapterEvent::Input { device_id: DeviceId(7), timestamp: Duration::from_millis(12), value: InputValue::Button { input_id: "BTN_A".into(), pressed: true } },
            AdapterEvent::Input { device_id: DeviceId(7), timestamp: Duration::from_millis(13), value: InputValue::Axis { axis_id: "LX".into(), value: -0.5 } },
            AdapterEvent::Input { device_id: DeviceId(7), timestamp: Duration::from_millis(14), value: InputValue::Trigger { trigger_id: "LT".into(), value: 0.75 } },
        ];
        assert!(matches!(events[0].normalized_input(), Some((DeviceId(7), _, super::NormalizedInputEvent::Button { input_id: "BTN_A", pressed: true }))));
        assert!(matches!(events[1].normalized_input(), Some((DeviceId(7), _, super::NormalizedInputEvent::Axis { axis_id: "LX", value: -0.5 }))));
        assert!(matches!(events[2].normalized_input(), Some((DeviceId(7), _, super::NormalizedInputEvent::Trigger { trigger_id: "LT", value: 0.75 }))));
        assert!(AdapterEvent::DeviceDisconnected { device_id: DeviceId(7) }.normalized_input().is_none());
    }

 
    #[test]
    fn disconnect_synthesizes_release_and_zero_events_before_device_removal() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceStateSnapshot { values, .. }) if values.is_empty()));
        adapter.input(
            DeviceId(7), Duration::from_millis(1),
            InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        ).unwrap();
        adapter.input(
            DeviceId(7), Duration::from_millis(2),
            InputValue::Axis { axis_id: "LX".into(), value: 0.6 },
        ).unwrap();
        adapter.input(
            DeviceId(7), Duration::from_millis(3),
            InputValue::Trigger { trigger_id: "LT".into(), value: 0.4 },
        ).unwrap();
        // Drain the original input events; the following queue must contain only resets + disconnect.
        for _ in 0..3 {
            assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { .. })));
        }
        adapter.disconnect(DeviceId(7)).unwrap();

        let mut resets = Vec::new();
        loop {
            match adapter.poll_event().unwrap() {
                AdapterEvent::Input { device_id, timestamp, value } => {
                    assert_eq!(device_id, DeviceId(7));
                    assert_eq!(timestamp, Duration::from_millis(3));
                    resets.push(value);
                }
                AdapterEvent::DeviceDisconnected { device_id } => {
                    assert_eq!(device_id, DeviceId(7));
                    break;
                }
                other => panic!("Unexpected event before disconnect: {other:?}"),
            }
        }
        assert_eq!(resets.len(), 3);
        assert!(resets.contains(&InputValue::Button { input_id: "BTN_A".into(), pressed: false }));
        assert!(resets.contains(&InputValue::Axis { axis_id: "LX".into(), value: 0.0 }));
        assert!(resets.contains(&InputValue::Trigger { trigger_id: "LT".into(), value: 0.0 }));
        assert_eq!(adapter.poll_event(), None);
    }

    #[test]
    fn disconnect_does_not_emit_reset_for_inputs_already_released() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.poll_event();
        adapter.poll_event();
        adapter.input(
            DeviceId(7), Duration::from_millis(1),
            InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        ).unwrap();
        adapter.input(
            DeviceId(7), Duration::from_millis(2),
            InputValue::Button { input_id: "BTN_A".into(), pressed: false },
        ).unwrap();
        adapter.disconnect(DeviceId(7)).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { value: InputValue::Button { pressed: true, .. }, .. })));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { value: InputValue::Button { pressed: false, .. }, .. })));
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::DeviceDisconnected { device_id: DeviceId(7) }));
    }

    #[test]
    fn device_error_resets_active_controls_before_terminating_session() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.poll_event();
        adapter.poll_event();
        adapter.input(DeviceId(7), Duration::from_millis(5), InputValue::Button { input_id: "BTN_A".into(), pressed: true }).unwrap();
        adapter.poll_event();
        adapter.fail_device(DeviceId(7), "read failure".into()).unwrap();
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::Input { device_id: DeviceId(7), timestamp: Duration::from_millis(5), value: InputValue::Button { input_id: "BTN_A".into(), pressed: false } }));
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::DeviceError { device_id: DeviceId(7), message: "read failure".into() }));
        assert_eq!(adapter.input(DeviceId(7), Duration::from_millis(6), InputValue::Button { input_id: "BTN_A".into(), pressed: true }), Err(AdapterError::DeviceNotConnected));
    }

    #[test]
    fn backend_failure_resets_all_controls_and_requires_recovery() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.poll_event();
        adapter.poll_event();
        adapter.input(DeviceId(7), Duration::from_millis(4), InputValue::Button { input_id: "BTN_A".into(), pressed: true }).unwrap();
        adapter.poll_event();
        adapter.fail_backend("backend stopped".into()).unwrap();
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::Input {
            device_id: DeviceId(7),
            timestamp: Duration::from_millis(4),
            value: InputValue::Button { input_id: "BTN_A".into(), pressed: false },
        }));
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::BackendError { message: "backend stopped".into() }));
        assert_eq!(adapter.connect(device()), Err(AdapterError::BackendUnavailable));
        adapter.recover_backend().unwrap();
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::BackendRecovered));
        assert_eq!(adapter.connect(device()), Err(AdapterError::DeviceIdAlreadyUsed));
        adapter.connect(DeviceDescriptor { id: DeviceId(8), name: "test-controller".into() }).unwrap();
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::DeviceConnected(DeviceDescriptor { id: DeviceId(8), name: "test-controller".into() })));
    }

    #[test]
    fn poll_event_is_fifo_and_none_only_reports_an_empty_queue() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.input(
            DeviceId(7), Duration::from_millis(1),
            InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        ).unwrap();
        adapter.input(
            DeviceId(7), Duration::from_millis(2),
            InputValue::Button { input_id: "BTN_A".into(), pressed: false },
        ).unwrap();

        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceStateSnapshot { values, .. }) if values.is_empty()));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { timestamp, value: InputValue::Button { pressed: true, .. }, .. }) if timestamp == Duration::from_millis(1)));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { timestamp, value: InputValue::Button { pressed: false, .. }, .. }) if timestamp == Duration::from_millis(2)));
        assert_eq!(adapter.poll_event(), None);
        adapter.input(
            DeviceId(7), Duration::from_millis(3),
            InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        ).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { timestamp, .. }) if timestamp == Duration::from_millis(3)));
    }


    #[test]
    fn adjacent_axis_updates_are_coalesced_but_buttons_are_barriers() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.poll_event();
        adapter.poll_event();
        adapter.input(DeviceId(7), Duration::from_millis(1), InputValue::Axis { axis_id: "LX".into(), value: 0.1 }).unwrap();
        adapter.input(DeviceId(7), Duration::from_millis(2), InputValue::Axis { axis_id: "LX".into(), value: 0.8 }).unwrap();
        assert_eq!(adapter.queue_diagnostics().unwrap().coalesced_events, 1);
        adapter.input(DeviceId(7), Duration::from_millis(3), InputValue::Button { input_id: "BTN_A".into(), pressed: true }).unwrap();
        adapter.input(DeviceId(7), Duration::from_millis(4), InputValue::Axis { axis_id: "LX".into(), value: 0.4 }).unwrap();
        assert_eq!(adapter.queue_diagnostics().unwrap().depth, 3);
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { timestamp, value: InputValue::Axis { value: 0.8, .. }, .. }) if timestamp == Duration::from_millis(2)));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { value: InputValue::Button { pressed: true, .. }, .. })));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { timestamp, value: InputValue::Axis { value: 0.4, .. }, .. }) if timestamp == Duration::from_millis(4)));
    }

    #[test]
    fn overflow_reserves_backend_error_and_requires_recovery() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        for index in 0..(super::INPUT_QUEUE_CAPACITY - 2) {
            let input_id = format!("BTN_{index}");
            adapter.input(
                DeviceId(7),
                Duration::from_millis(index as u64 + 1),
                InputValue::Button { input_id, pressed: true },
            ).unwrap();
        }
        assert_eq!(
            adapter.input(
                DeviceId(7),
                Duration::from_millis((super::INPUT_QUEUE_CAPACITY - 1) as u64),
                InputValue::Button { input_id: "OVERFLOW".into(), pressed: true },
            ),
            Err(AdapterError::QueueOverflow),
        );
        let diagnostics = adapter.queue_diagnostics().unwrap();
        assert_eq!(diagnostics.capacity, super::INPUT_QUEUE_CAPACITY);
        assert_eq!(diagnostics.depth, super::INPUT_QUEUE_CAPACITY + 1);
        assert_eq!(diagnostics.high_water_mark, super::INPUT_QUEUE_CAPACITY + 1);
        assert_eq!(diagnostics.overflow_count, 1);
        assert_eq!(adapter.input(
            DeviceId(7),
            Duration::from_millis(300),
            InputValue::Button { input_id: "LATE".into(), pressed: true },
        ), Err(AdapterError::BackendUnavailable));
        assert_eq!(adapter.recover_backend(), Err(AdapterError::QueueOverflow));

        for index in 0..super::INPUT_QUEUE_CAPACITY {
            let event = adapter.poll_event().expect("queued event must remain before overflow marker");
            if index == 0 {
                assert!(matches!(event, AdapterEvent::DeviceConnected(_)));
            } else if index == 1 {
                assert!(matches!(event, AdapterEvent::DeviceStateSnapshot { values, .. } if values.is_empty()));
            } else {
                assert!(matches!(event, AdapterEvent::Input { .. }));
            }
        }
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::BackendError { message: "input event queue overflow".into() }));
        adapter.recover_backend().unwrap();
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::BackendRecovered));
        adapter.connect(DeviceDescriptor { id: DeviceId(8), name: "fresh-controller".into() }).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceStateSnapshot { values, .. }) if values.is_empty()));
    }


    #[test]
    fn rejects_unbounded_metadata_and_control_identifiers() {
        let mut adapter = FakeInputAdapter::default();
        let long_name = "n".repeat(super::MAX_DEVICE_NAME_BYTES + 1);
        assert_eq!(
            adapter.connect(DeviceDescriptor { id: DeviceId(9), name: long_name }),
            Err(AdapterError::InvalidDescriptor),
        );
        adapter.connect(device()).unwrap();
        assert_eq!(
            adapter.input(
                DeviceId(7),
                Duration::from_millis(1),
                InputValue::Button { input_id: "x".repeat(super::MAX_CONTROL_ID_BYTES + 1), pressed: true },
            ),
            Err(AdapterError::InvalidInput),
        );
        adapter.fail_device(DeviceId(7), "e".repeat(super::MAX_ERROR_MESSAGE_BYTES + 20)).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceStateSnapshot { values, .. }) if values.is_empty()));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceError { message, .. }) if message.len() == super::MAX_ERROR_MESSAGE_BYTES));
    }

    #[test]
    fn shutdown_discards_pending_events_and_rejects_new_work() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.shutdown();
        assert_eq!(adapter.poll_event(), None);
        assert_eq!(adapter.connect(device()), Err(AdapterError::AlreadyShutdown));
    }
    fn fill_queue_with_active_buttons(adapter: &mut FakeInputAdapter) {
        adapter.connect(DeviceDescriptor { id: DeviceId(900), name: "overflow-test".into() }).unwrap();
        for index in 0..254u64 {
            adapter.input(DeviceId(900), Duration::from_millis(index + 1),
                InputValue::Button { input_id: format!("BTN_{index}"), pressed: true }).unwrap();
        }
    }

    #[test]
    fn disconnect_reports_overflow_while_resetting_active_controls() {
        let mut adapter = FakeInputAdapter::default();
        fill_queue_with_active_buttons(&mut adapter);
        assert_eq!(adapter.disconnect(DeviceId(900)), Err(AdapterError::QueueOverflow));
        let diagnostics = adapter.queue_diagnostics().unwrap();
        assert_eq!(diagnostics.overflow_count, 1);
        assert_eq!(diagnostics.depth, 257);
    }

    #[test]
    fn device_failure_reports_overflow_while_resetting_active_controls() {
        let mut adapter = FakeInputAdapter::default();
        fill_queue_with_active_buttons(&mut adapter);
        assert_eq!(adapter.fail_device(DeviceId(900), "failure".into()), Err(AdapterError::QueueOverflow));
        assert_eq!(adapter.queue_diagnostics().unwrap().overflow_count, 1);
    }

    #[test]
    fn backend_failure_reports_overflow_while_resetting_active_controls() {
        let mut adapter = FakeInputAdapter::default();
        fill_queue_with_active_buttons(&mut adapter);
        assert_eq!(adapter.fail_backend("backend failure".into()), Err(AdapterError::QueueOverflow));
        let diagnostics = adapter.queue_diagnostics().unwrap();
        assert_eq!(diagnostics.overflow_count, 1);
        assert_eq!(diagnostics.depth, 257);
    }

}
