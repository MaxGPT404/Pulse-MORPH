//! Lifecycle and ordering gate between an input adapter and MORPH mapping.
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use crate::input_adapter::{AdapterEvent, DeviceId};
use crate::input_mapping::NormalizedInputEvent;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputEventProcessorError { DeviceAlreadyConnected, DeviceIdAlreadyRetired, DeviceNotConnected, NonMonotonicTimestamp, BackendUnavailable, BackendAlreadyAvailable }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProcessedInputEvent<'a> {
    DeviceConnected { device_id: DeviceId },
    Input { device_id: DeviceId, timestamp: Duration, event: NormalizedInputEvent<'a> },
    DeviceDisconnected { device_id: DeviceId, reason: Option<&'a str> },
    BackendReset { message: &'a str },
    BackendRecovered,
}
pub struct InputEventProcessor {
    connected: HashSet<DeviceId>,
    highest_device_id: Option<DeviceId>,
    last_timestamp: HashMap<DeviceId, Duration>,
    backend_available: bool,
}
impl Default for InputEventProcessor {
    fn default() -> Self {
        Self { connected: HashSet::new(), highest_device_id: None, last_timestamp: HashMap::new(), backend_available: true }
    }
}
impl InputEventProcessor {
    pub fn process<'a>(&mut self, event: &'a AdapterEvent) -> Result<Option<ProcessedInputEvent<'a>>, InputEventProcessorError> {
        match event {
            AdapterEvent::DeviceConnected(descriptor) => {
                if !self.backend_available { return Err(InputEventProcessorError::BackendUnavailable); }
                if self.connected.contains(&descriptor.id) { return Err(InputEventProcessorError::DeviceAlreadyConnected); }
                if self.highest_device_id.is_some_and(|last| descriptor.id.0 <= last.0) {
                    return Err(InputEventProcessorError::DeviceIdAlreadyRetired);
                }
                self.highest_device_id = Some(descriptor.id);
                self.connected.insert(descriptor.id);
                Ok(Some(ProcessedInputEvent::DeviceConnected { device_id: descriptor.id }))
            }
            AdapterEvent::Input { device_id, timestamp, .. } => {
                if !self.backend_available { return Err(InputEventProcessorError::BackendUnavailable); }
                if !self.connected.contains(device_id) { return Err(InputEventProcessorError::DeviceNotConnected); }
                if self.last_timestamp.get(device_id).is_some_and(|last| timestamp < last) { return Err(InputEventProcessorError::NonMonotonicTimestamp); }
                self.last_timestamp.insert(*device_id, *timestamp);
                let (_, _, normalized) = event.normalized_input().expect("Input event must normalize");
                Ok(Some(ProcessedInputEvent::Input { device_id: *device_id, timestamp: *timestamp, event: normalized }))
            }
            AdapterEvent::DeviceDisconnected { device_id } => {
                if !self.backend_available { return Err(InputEventProcessorError::BackendUnavailable); }
                if !self.connected.remove(device_id) { return Err(InputEventProcessorError::DeviceNotConnected); }
                self.last_timestamp.remove(device_id);
                Ok(Some(ProcessedInputEvent::DeviceDisconnected { device_id: *device_id, reason: None }))
            }
            AdapterEvent::DeviceError { device_id, message } => {
                if !self.backend_available { return Err(InputEventProcessorError::BackendUnavailable); }
                if !self.connected.remove(device_id) {
                    return Err(InputEventProcessorError::DeviceNotConnected);
                }
                self.last_timestamp.remove(device_id);
                Ok(Some(ProcessedInputEvent::DeviceDisconnected { device_id: *device_id, reason: Some(message) }))
            }
            AdapterEvent::BackendError { message } => {
                if !self.backend_available { return Err(InputEventProcessorError::BackendUnavailable); }
                self.connected.clear();
                self.last_timestamp.clear();
                self.backend_available = false;
                Ok(Some(ProcessedInputEvent::BackendReset { message }))
            }
            AdapterEvent::BackendRecovered => {
                if self.backend_available { return Err(InputEventProcessorError::BackendAlreadyAvailable); }
                self.backend_available = true;
                Ok(Some(ProcessedInputEvent::BackendRecovered))
            }
        }
    }
    pub fn is_connected(&self, device_id: DeviceId) -> bool { self.connected.contains(&device_id) }
}
#[cfg(test)]
mod tests {
    use super::{InputEventProcessor, InputEventProcessorError, ProcessedInputEvent};
    use crate::input_adapter::{AdapterEvent, DeviceDescriptor, DeviceId, InputValue};
    use crate::input_mapping::NormalizedInputEvent;
    use std::time::Duration;
    fn connected() -> AdapterEvent { AdapterEvent::DeviceConnected(DeviceDescriptor { id: DeviceId(9), name: "test".into() }) }
    fn input(ms: u64) -> AdapterEvent { AdapterEvent::Input { device_id: DeviceId(9), timestamp: Duration::from_millis(ms), value: InputValue::Button { input_id: "BTN_A".into(), pressed: true } } }
    #[test] fn only_connected_devices_reach_normalized_input() {
        let mut p=InputEventProcessor::default(); assert_eq!(p.process(&input(1)),Err(InputEventProcessorError::DeviceNotConnected)); p.process(&connected()).unwrap();
        assert!(matches!(p.process(&input(1)).unwrap(),Some(ProcessedInputEvent::Input{event:NormalizedInputEvent::Button{input_id:"BTN_A",pressed:true},..})));
    }
    #[test] fn disconnect_blocks_late_events() {
        let mut p=InputEventProcessor::default(); p.process(&connected()).unwrap(); p.process(&input(10)).unwrap();
        p.process(&AdapterEvent::DeviceDisconnected{device_id:DeviceId(9)}).unwrap(); assert!(!p.is_connected(DeviceId(9)));
        assert_eq!(p.process(&input(11)),Err(InputEventProcessorError::DeviceNotConnected));
    }
    #[test] fn duplicate_connect_and_non_monotonic_events_are_rejected() {
        let mut p=InputEventProcessor::default(); p.process(&connected()).unwrap(); assert_eq!(p.process(&connected()),Err(InputEventProcessorError::DeviceAlreadyConnected));
        p.process(&input(10)).unwrap(); assert_eq!(p.process(&input(9)),Err(InputEventProcessorError::NonMonotonicTimestamp));
    }
    #[test]
    fn previous_session_events_are_rejected_after_reconnect_with_new_device_id() {
        let mut p = InputEventProcessor::default();
        p.process(&connected()).unwrap();
        p.process(&input(100)).unwrap();
        p.process(&AdapterEvent::DeviceDisconnected { device_id: DeviceId(9) }).unwrap();
        assert_eq!(p.process(&connected()), Err(InputEventProcessorError::DeviceIdAlreadyRetired));

        let next_session = AdapterEvent::DeviceConnected(DeviceDescriptor {
            id: DeviceId(10),
            name: "test".into(),
        });
        p.process(&next_session).unwrap();

        let stale = AdapterEvent::Input {
            device_id: DeviceId(9),
            timestamp: Duration::from_millis(101),
            value: InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        };
        assert_eq!(p.process(&stale), Err(InputEventProcessorError::DeviceNotConnected));

        let fresh = AdapterEvent::Input {
            device_id: DeviceId(10),
            timestamp: Duration::from_millis(1),
            value: InputValue::Button { input_id: "BTN_A".into(), pressed: true },
        };
        assert!(p.process(&fresh).is_ok());
    }
    #[test] fn device_error_invalidates_only_a_connected_device() {
        let mut p = InputEventProcessor::default();
        p.process(&connected()).unwrap();
        let error = AdapterEvent::DeviceError {
            device_id: DeviceId(9),
            message: "device read failed".into(),
        };
        assert_eq!(
            p.process(&error).unwrap(),
            Some(ProcessedInputEvent::DeviceDisconnected { device_id: DeviceId(9), reason: Some("device read failed") })
        );
        assert!(!p.is_connected(DeviceId(9)));
        assert_eq!(p.process(&error), Err(InputEventProcessorError::DeviceNotConnected));
    }

    #[test] fn device_error_for_unknown_device_is_rejected() {
        let mut p = InputEventProcessor::default();
        let error = AdapterEvent::DeviceError {
            device_id: DeviceId(9),
            message: "stale error".into(),
        };
        assert_eq!(p.process(&error), Err(InputEventProcessorError::DeviceNotConnected));
        assert!(!p.is_connected(DeviceId(9)));
    }

    #[test] fn backend_error_invalidates_all_devices() {
        let mut p=InputEventProcessor::default(); p.process(&connected()).unwrap();
        assert_eq!(p.process(&AdapterEvent::BackendError{message:"backend stopped".into()}).unwrap(),Some(ProcessedInputEvent::BackendReset { message: "backend stopped" }));
        assert!(!p.is_connected(DeviceId(9)));
        assert_eq!(p.process(&AdapterEvent::BackendRecovered), Ok(Some(ProcessedInputEvent::BackendRecovered)));
        assert_eq!(p.process(&connected()), Err(InputEventProcessorError::DeviceIdAlreadyRetired));
    }

    #[test]
    fn backend_must_recover_before_devices_can_reconnect() {
        let mut p = InputEventProcessor::default();
        p.process(&connected()).unwrap();
        p.process(&AdapterEvent::BackendError { message: "backend stopped".into() }).unwrap();
        assert_eq!(p.process(&connected()), Err(InputEventProcessorError::BackendUnavailable));
        assert_eq!(p.process(&input(1)), Err(InputEventProcessorError::BackendUnavailable));
        assert_eq!(p.process(&AdapterEvent::BackendRecovered), Ok(Some(ProcessedInputEvent::BackendRecovered)));
        let next_session = AdapterEvent::DeviceConnected(DeviceDescriptor { id: DeviceId(10), name: "test".into() });
        assert!(p.process(&next_session).is_ok());
    }

    #[test]
    fn backend_failure_is_terminal_until_recovery_and_rejects_late_lifecycle_events() {
        let mut p = InputEventProcessor::default();
        p.process(&connected()).unwrap();
        p.process(&AdapterEvent::BackendError { message: "first failure".into() }).unwrap();

        assert_eq!(
            p.process(&AdapterEvent::BackendError { message: "duplicate failure".into() }),
            Err(InputEventProcessorError::BackendUnavailable)
        );
        assert_eq!(
            p.process(&AdapterEvent::DeviceDisconnected { device_id: DeviceId(9) }),
            Err(InputEventProcessorError::BackendUnavailable)
        );
        assert_eq!(
            p.process(&AdapterEvent::DeviceError { device_id: DeviceId(9), message: "late device error".into() }),
            Err(InputEventProcessorError::BackendUnavailable)
        );

        assert_eq!(
            p.process(&AdapterEvent::BackendRecovered),
            Ok(Some(ProcessedInputEvent::BackendRecovered))
        );
        assert_eq!(
            p.process(&AdapterEvent::BackendError { message: "second failure".into() }),
            Ok(Some(ProcessedInputEvent::BackendReset { message: "second failure" }))
        );
    }

    #[test]
    fn duplicate_backend_recovery_is_rejected() {
        let mut p = InputEventProcessor::default();
        assert_eq!(
            p.process(&AdapterEvent::BackendRecovered),
            Err(InputEventProcessorError::BackendAlreadyAvailable)
        );
    }

    #[test]
    fn device_ids_are_monotonic_and_retired_session_state_is_released() {
        let mut p = InputEventProcessor::default();
        p.process(&connected()).unwrap();
        p.process(&input(10)).unwrap();
        assert_eq!(p.last_timestamp.len(), 1);
        p.process(&AdapterEvent::DeviceDisconnected { device_id: DeviceId(9) }).unwrap();
        assert!(p.last_timestamp.is_empty());

        let older = AdapterEvent::DeviceConnected(DeviceDescriptor {
            id: DeviceId(8),
            name: "older-session".into(),
        });
        assert_eq!(p.process(&older), Err(InputEventProcessorError::DeviceIdAlreadyRetired));

        let newer = AdapterEvent::DeviceConnected(DeviceDescriptor {
            id: DeviceId(10),
            name: "newer-session".into(),
        });
        assert!(p.process(&newer).is_ok());
        p.process(&AdapterEvent::BackendError { message: "reset".into() }).unwrap();
        assert!(p.last_timestamp.is_empty());
    }

    #[test]
    fn processor_mapping_and_router_reject_events_after_disconnect_and_reconnect() {
        use crate::action_router::{route_semantic_event, ActionRoutingContext, ActionTarget};
        use crate::input_mapping::InputMappingProfile;
        use crate::mode::UiMode;
        const PROFILE: &str = include_str!("../../../hardware/input-mappings/morph-generic-example.json");
        let profile = InputMappingProfile::from_json(PROFILE).unwrap();
        let mut processor = InputEventProcessor::default();
        let connected = AdapterEvent::DeviceConnected(DeviceDescriptor { id: DeviceId(9), name: "test".into() });
        processor.process(&connected).unwrap();
        let menu = AdapterEvent::Input { device_id: DeviceId(9), timestamp: Duration::from_millis(100), value: InputValue::Button { input_id: "BTN_MENU".into(), pressed: true } };
        let processed = processor.process(&menu).unwrap().unwrap();
        let ProcessedInputEvent::Input { event, .. } = processed else { panic!("Expected input"); };
        let semantic = profile.map_event(UiMode::ConsoleGame, event).unwrap().unwrap();
        let routed = route_semantic_event(ActionRoutingContext { mode: UiMode::ConsoleGame, foreground_application: None }, semantic).unwrap();
        assert_eq!(routed.target, ActionTarget::System);
        processor.process(&AdapterEvent::DeviceDisconnected { device_id: DeviceId(9) }).unwrap();
        assert_eq!(processor.process(&menu), Err(InputEventProcessorError::DeviceNotConnected));
        assert_eq!(processor.process(&connected), Err(InputEventProcessorError::DeviceIdAlreadyRetired));
        let next_session = AdapterEvent::DeviceConnected(DeviceDescriptor { id: DeviceId(10), name: "test".into() });
        processor.process(&next_session).unwrap();
        let stale = AdapterEvent::Input { device_id: DeviceId(9), timestamp: Duration::from_millis(101), value: InputValue::Button { input_id: "BTN_MENU".into(), pressed: true } };
        assert_eq!(processor.process(&stale), Err(InputEventProcessorError::DeviceNotConnected));
        let fresh = AdapterEvent::Input { device_id: DeviceId(10), timestamp: Duration::from_millis(1), value: InputValue::Button { input_id: "BTN_MENU".into(), pressed: true } };
        assert!(processor.process(&fresh).is_ok());
    }

}
