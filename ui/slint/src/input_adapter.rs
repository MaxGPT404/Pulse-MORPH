//! Platform-neutral contract and deterministic fake for input backends.

use std::collections::{HashSet, VecDeque};
use std::time::Duration;
use crate::input_mapping::NormalizedInputEvent;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct DeviceId(pub u64);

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
pub enum AdapterEvent {
    DeviceConnected(DeviceDescriptor),
    Input {
        device_id: DeviceId,
        timestamp: Duration,
        value: InputValue,
    },
    DeviceDisconnected { device_id: DeviceId },
    DeviceError { device_id: DeviceId, message: String },
    BackendError { message: String },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterError {
    AlreadyShutdown,
    DeviceNotConnected,
    DeviceAlreadyConnected,
    InvalidInput,
    NonMonotonicTimestamp,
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
pub trait InputAdapter {
    fn poll_event(&mut self) -> Option<AdapterEvent>;
    fn shutdown(&mut self);
}

/// Deterministic test adapter. It simulates lifecycle and validation without hardware.
#[derive(Default)]
pub struct FakeInputAdapter {
    connected: HashSet<DeviceId>,
    last_timestamp: std::collections::HashMap<DeviceId, Duration>,
    events: VecDeque<AdapterEvent>,
    shutdown: bool,
}

impl FakeInputAdapter {
    pub fn connect(&mut self, descriptor: DeviceDescriptor) -> Result<(), AdapterError> {
        self.ensure_running()?;
        if !self.connected.insert(descriptor.id) {
            return Err(AdapterError::DeviceAlreadyConnected);
        }
        self.last_timestamp.remove(&descriptor.id);
        self.events.push_back(AdapterEvent::DeviceConnected(descriptor));
        Ok(())
    }

    pub fn input(
        &mut self,
        device_id: DeviceId,
        timestamp: Duration,
        value: InputValue,
    ) -> Result<(), AdapterError> {
        self.ensure_running()?;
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
        self.events.push_back(AdapterEvent::Input { device_id, timestamp, value });
        Ok(())
    }

    pub fn disconnect(&mut self, device_id: DeviceId) -> Result<(), AdapterError> {
        self.ensure_running()?;
        if !self.connected.remove(&device_id) {
            return Err(AdapterError::DeviceNotConnected);
        }
        self.last_timestamp.remove(&device_id);
        self.events.push_back(AdapterEvent::DeviceDisconnected { device_id });
        Ok(())
    }

    fn ensure_running(&self) -> Result<(), AdapterError> {
        if self.shutdown { Err(AdapterError::AlreadyShutdown) } else { Ok(()) }
    }
}

impl InputAdapter for FakeInputAdapter {
    fn poll_event(&mut self) -> Option<AdapterEvent> {
        if self.shutdown { None } else { self.events.pop_front() }
    }

    fn shutdown(&mut self) {
        self.connected.clear();
        self.last_timestamp.clear();
        self.events.clear();
        self.shutdown = true;
    }
}

fn valid_input(value: &InputValue) -> bool {
    match value {
        InputValue::Button { input_id, .. } => !input_id.trim().is_empty(),
        InputValue::Axis { axis_id, value } => {
            !axis_id.trim().is_empty() && value.is_finite() && (-1.0..=1.0).contains(value)
        }
        InputValue::Trigger { trigger_id, value } => {
            !trigger_id.trim().is_empty() && value.is_finite() && (0.0..=1.0).contains(value)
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
    fn connect_precedes_input_and_disconnect_ends_session() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.input(
            DeviceId(7), Duration::from_millis(10),
            InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        ).unwrap();
        adapter.disconnect(DeviceId(7)).unwrap();
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::DeviceConnected(_))));
        assert!(matches!(adapter.poll_event(), Some(AdapterEvent::Input { .. })));
        assert_eq!(adapter.poll_event(), Some(AdapterEvent::DeviceDisconnected { device_id: DeviceId(7) }));
        assert_eq!(adapter.input(
            DeviceId(7), Duration::from_millis(20),
            InputValue::Button { input_id: "BTN_A".into(), pressed: false },
        ), Err(AdapterError::DeviceNotConnected));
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
    fn reconnect_starts_a_fresh_timestamp_sequence() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.input(
            DeviceId(7), Duration::from_secs(5),
            InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        ).unwrap();
        adapter.disconnect(DeviceId(7)).unwrap();
        adapter.connect(device()).unwrap();
        assert!(adapter.input(
            DeviceId(7), Duration::from_millis(1),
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
    fn shutdown_discards_pending_events_and_rejects_new_work() {
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.shutdown();
        assert_eq!(adapter.poll_event(), None);
        assert_eq!(adapter.connect(device()), Err(AdapterError::AlreadyShutdown));
    }
}
