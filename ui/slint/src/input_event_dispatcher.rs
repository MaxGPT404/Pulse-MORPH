//! Оркестрация одного события: адаптер → lifecycle gate → профиль → маршрутизатор → потребитель.

use crate::action_router::{
    dispatch_routed_event, route_semantic_event, ActionRoutingContext, RoutingError,
    RoutedActionSink,
};
use crate::app_session::ApplicationSession;
use crate::input_adapter::{InputAdapter};
use crate::input_event_processor::{
    InputEventProcessor, InputEventProcessorError, ProcessedInputEvent,
};
use crate::input_mapping::InputMappingProfile;
use crate::mode::UiMode;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DispatchOutcome {
    NoEvent,
    DeviceConnected { device_id: crate::input_adapter::DeviceId },
    DeviceStateSynchronized { device_id: crate::input_adapter::DeviceId, applied_controls: usize },
    InputMapped,
    InputUnmapped,
    DeviceDisconnected { device_id: crate::input_adapter::DeviceId, reason: Option<String> },
    BackendReset { message: String },
    BackendRecovered,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DispatchError {
    Processor(InputEventProcessorError),
    Mapping(&'static str),
    Routing(RoutingError),
}

/// Owns the lifecycle gate and processes at most one queued adapter event per call.
/// The caller controls polling cadence and supplies the current mode/session snapshot.
#[derive(Default)]
pub struct InputEventDispatcher {
    processor: InputEventProcessor,
}

impl InputEventDispatcher {
    pub fn dispatch_next<A: InputAdapter, S: RoutedActionSink>(
        &mut self,
        adapter: &mut A,
        profile: &InputMappingProfile,
        mode: UiMode,
        foreground_application: Option<&ApplicationSession>,
        sink: &mut S,
    ) -> Result<DispatchOutcome, DispatchError> {
        let Some(event) = adapter.poll_event() else {
            return Ok(DispatchOutcome::NoEvent);
        };

        let processed = match self.processor.process(&event) {
            Ok(processed) => processed,
            Err(error) => {
                if let crate::input_adapter::AdapterEvent::DeviceStateSnapshot { device_id, .. } = &event {
                    sink.on_device_reset(*device_id);
                }
                return Err(DispatchError::Processor(error));
            }
        };

        match processed {
            None => Ok(DispatchOutcome::NoEvent),
            Some(ProcessedInputEvent::DeviceConnected { device_id }) => {
                Ok(DispatchOutcome::DeviceConnected { device_id })
            }
            Some(ProcessedInputEvent::DeviceStateSnapshot { device_id, values, .. }) => {
                let mut routed = Vec::new();
                for value in values {
                    let normalized = match value { crate::input_adapter::InputValue::Button { input_id, pressed } => crate::input_mapping::NormalizedInputEvent::Button { input_id, pressed: *pressed }, crate::input_adapter::InputValue::Axis { axis_id, value } => crate::input_mapping::NormalizedInputEvent::Axis { axis_id, value: *value }, crate::input_adapter::InputValue::Trigger { trigger_id, value } => crate::input_mapping::NormalizedInputEvent::Trigger { trigger_id, value: *value } };
                    let semantic = match profile.map_event(mode, normalized) { Ok(Some(v)) => v, Ok(None) => continue, Err(e) => { self.processor.invalidate_device(device_id); sink.on_device_reset(device_id); return Err(DispatchError::Mapping(e)); } };
                    match route_semantic_event(ActionRoutingContext { mode, foreground_application }, semantic) { Ok(v) => routed.push(v), Err(e) => { self.processor.invalidate_device(device_id); sink.on_device_reset(device_id); return Err(DispatchError::Routing(e)); } }
                }
                sink.on_device_reset(device_id); let applied_controls = routed.len(); for event in routed { dispatch_routed_event(sink, event); }
                Ok(DispatchOutcome::DeviceStateSynchronized { device_id, applied_controls })
            }
            Some(ProcessedInputEvent::DeviceDisconnected { device_id, reason }) => {
                Ok(DispatchOutcome::DeviceDisconnected { device_id, reason: reason.map(str::to_owned) })
            }
            Some(ProcessedInputEvent::BackendReset { message }) => {
                sink.on_backend_reset();
                Ok(DispatchOutcome::BackendReset { message: message.to_owned() })
            }
            Some(ProcessedInputEvent::BackendRecovered) => {
                Ok(DispatchOutcome::BackendRecovered)
            }
            Some(ProcessedInputEvent::Input { event, .. }) => {
                let Some(semantic) = profile.map_event(mode, event)
                    .map_err(DispatchError::Mapping)? else {
                    return Ok(DispatchOutcome::InputUnmapped);
                };
                let routed = route_semantic_event(
                    ActionRoutingContext { mode, foreground_application },
                    semantic,
                ).map_err(DispatchError::Routing)?;
                dispatch_routed_event(sink, routed);
                Ok(DispatchOutcome::InputMapped)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DispatchError, DispatchOutcome, InputEventDispatcher};
    use crate::action_router::RoutedActionSink;
    use crate::input_adapter::{
        DeviceDescriptor, DeviceId, FakeInputAdapter, InputAdapter, InputValue,
    };
    use crate::input_mapping::{InputMappingProfile, SemanticInputEvent};
    use crate::mode::UiMode;
    use std::time::Duration;

    const PROFILE: &str = include_str!("../../../hardware/input-mappings/morph-generic-example.json");

    #[derive(Default)]
    struct Sink { system: usize, shell: usize, application: usize, resets: usize, device_resets: usize }

    impl RoutedActionSink for Sink {
        fn on_system_event(&mut self, _: SemanticInputEvent<'_>) { self.system += 1; }
        fn on_shell_event(&mut self, _: SemanticInputEvent<'_>) { self.shell += 1; }
        fn on_application_event(&mut self, _: SemanticInputEvent<'_>) { self.application += 1; }
        fn on_backend_reset(&mut self) { self.resets += 1; }
        fn on_device_reset(&mut self, _device_id: DeviceId) { self.device_resets += 1; }
    }

    struct SingleEventAdapter(Option<crate::input_adapter::AdapterEvent>);
    impl InputAdapter for SingleEventAdapter { fn poll_event(&mut self) -> Option<crate::input_adapter::AdapterEvent> { self.0.take() } fn shutdown(&mut self) {} }

    fn device() -> DeviceDescriptor {
        DeviceDescriptor { id: DeviceId(1), name: "dispatcher-test".into() }
    }

    #[test]
    fn invalid_snapshot_resets_device_consumer_and_retires_session() {
        let profile = InputMappingProfile::from_json(PROFILE).unwrap();
        let mut adapter = SingleEventAdapter(Some(crate::input_adapter::AdapterEvent::DeviceConnected(device())));
        let mut dispatcher = InputEventDispatcher::default();
        let mut sink = Sink::default();
        dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink).unwrap();
        let mut invalid = SingleEventAdapter(Some(crate::input_adapter::AdapterEvent::DeviceStateSnapshot { device_id: DeviceId(1), timestamp: Duration::ZERO, values: vec![InputValue::Button { input_id: "BTN_A".into(), pressed: false }] }));
        assert_eq!(dispatcher.dispatch_next(&mut invalid, &profile, UiMode::ConsoleGame, None, &mut sink), Err(DispatchError::Processor(crate::input_event_processor::InputEventProcessorError::InvalidDeviceStateSnapshot)));
        assert_eq!(sink.device_resets, 1);
        let mut late = SingleEventAdapter(Some(crate::input_adapter::AdapterEvent::Input { device_id: DeviceId(1), timestamp: Duration::from_millis(1), value: InputValue::Button { input_id: "BTN_A".into(), pressed: true } }));
        assert_eq!(dispatcher.dispatch_next(&mut late, &profile, UiMode::ConsoleGame, None, &mut sink), Err(DispatchError::Processor(crate::input_event_processor::InputEventProcessorError::DeviceNotConnected)));
    }

    #[test]
    fn failed_snapshot_routing_retires_device_before_later_live_input() {
        let profile = InputMappingProfile::from_json(PROFILE).unwrap();
        let mut dispatcher = InputEventDispatcher::default();
        let mut sink = Sink::default();
        let mut connected = SingleEventAdapter(Some(crate::input_adapter::AdapterEvent::DeviceConnected(device())));
        dispatcher.dispatch_next(&mut connected, &profile, UiMode::ConsoleGame, None, &mut sink).unwrap();

        let mut snapshot = SingleEventAdapter(Some(crate::input_adapter::AdapterEvent::DeviceStateSnapshot {
            device_id: DeviceId(1),
            timestamp: Duration::ZERO,
            values: vec![InputValue::Axis { axis_id: "STICK_LEFT_X".into(), value: 0.5 }],
        }));
        assert_eq!(
            dispatcher.dispatch_next(&mut snapshot, &profile, UiMode::ConsoleGame, None, &mut sink),
            Err(DispatchError::Routing(crate::action_router::RoutingError::NoForegroundApplication)),
        );
        assert_eq!(sink.device_resets, 1);

        let mut late = SingleEventAdapter(Some(crate::input_adapter::AdapterEvent::Input {
            device_id: DeviceId(1),
            timestamp: Duration::from_millis(1),
            value: InputValue::Axis { axis_id: "STICK_LEFT_X".into(), value: 0.6 },
        }));
        assert_eq!(
            dispatcher.dispatch_next(&mut late, &profile, UiMode::ConsoleGame, None, &mut sink),
            Err(DispatchError::Processor(crate::input_event_processor::InputEventProcessorError::DeviceNotConnected)),
        );
    }

    #[test]
    fn dispatches_mapped_system_input_and_reports_lifecycle_separately() {
        let profile = InputMappingProfile::from_json(PROFILE).unwrap();
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.input(DeviceId(1), Duration::from_millis(1), InputValue::Button {
            input_id: "BTN_MENU".into(), pressed: true,
        }).unwrap();
        let mut dispatcher = InputEventDispatcher::default();
        let mut sink = Sink::default();

        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::DeviceConnected { device_id: DeviceId(1) }));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::DeviceStateSynchronized { device_id: DeviceId(1), applied_controls: 0 }));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::InputMapped));
        assert_eq!(sink.system, 1);
        assert_eq!(sink.shell + sink.application, 0);
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::NoEvent));
    }

    #[test]
    fn disconnect_prevents_later_input_from_reaching_sink() {
        let profile = InputMappingProfile::from_json(PROFILE).unwrap();
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.input(DeviceId(1), Duration::from_millis(1), InputValue::Button {
            input_id: "BTN_MENU".into(), pressed: true,
        }).unwrap();
        adapter.disconnect(DeviceId(1)).unwrap();
        let mut dispatcher = InputEventDispatcher::default();
        let mut sink = Sink::default();

        dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink).unwrap();
        dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink).unwrap();
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::InputMapped));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::InputMapped));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::DeviceDisconnected { device_id: DeviceId(1), reason: None }));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::NoEvent));
        assert_eq!(sink.system, 2);
    }

    #[test]
    fn reconnect_snapshot_restores_control_held_during_backend_failure() {
        let profile = InputMappingProfile::from_json(PROFILE).unwrap();
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(DeviceDescriptor { id: DeviceId(1), name: "test-controller".into() }).unwrap();
        adapter.input(
            DeviceId(1),
            Duration::from_millis(1),
            InputValue::Button { input_id: "BTN_MENU".into(), pressed: true },
        ).unwrap();

        adapter.fail_backend("temporary backend failure".into()).unwrap();
        adapter.recover_backend().unwrap();
        adapter.connect_with_snapshot(
            DeviceDescriptor { id: DeviceId(2), name: "test-controller".into() },
            Duration::ZERO,
            vec![InputValue::Button { input_id: "BTN_MENU".into(), pressed: true }],
        ).unwrap();

        let mut dispatcher = InputEventDispatcher::default();
        let mut sink = Sink::default();
        let mut outcomes = Vec::new();
        for _ in 0..16 {
            let outcome = dispatcher.dispatch_next(
                &mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink,
            ).unwrap();
            if outcome == DispatchOutcome::NoEvent { break; }
            outcomes.push(outcome);
        }

        assert!(outcomes.contains(&DispatchOutcome::BackendReset {
            message: "temporary backend failure".into(),
        }));
        assert!(outcomes.contains(&DispatchOutcome::BackendRecovered));
        assert!(outcomes.contains(&DispatchOutcome::DeviceStateSynchronized {
            device_id: DeviceId(2),
            applied_controls: 1,
        }));
        assert_eq!(sink.system, 3, "initial press, fail-safe release, and snapshot press must all be routed");
        assert_eq!(sink.resets, 1);
        assert_eq!(sink.device_resets, 2);
    }

    #[test]
    fn backend_failure_requires_recovery_before_dispatch_continues() {
        let profile = InputMappingProfile::from_json(PROFILE).unwrap();
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.fail_backend("test failure".into()).unwrap();
        adapter.recover_backend().unwrap();
        let mut dispatcher = InputEventDispatcher::default();
        let mut sink = Sink::default();

        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::DeviceConnected { device_id: DeviceId(1) }));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::DeviceStateSynchronized { device_id: DeviceId(1), applied_controls: 0 }));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::BackendReset { message: "test failure".into() }));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::BackendRecovered));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::NoEvent));
        assert_eq!(sink.resets, 1, "backend reset must clear consumer state exactly once");
    }

    #[test]
    fn device_error_reason_is_preserved_for_diagnostics() {
        let profile = InputMappingProfile::from_json(PROFILE).unwrap();
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.fail_device(DeviceId(1), "controller read failed".into()).unwrap();
        let mut dispatcher = InputEventDispatcher::default();
        let mut sink = Sink::default();
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::DeviceConnected { device_id: DeviceId(1) }));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::DeviceStateSynchronized { device_id: DeviceId(1), applied_controls: 0 }));
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, None, &mut sink), Ok(DispatchOutcome::DeviceDisconnected { device_id: DeviceId(1), reason: Some("controller read failed".into()) }));
    }

    #[test]
    fn foreground_application_context_is_forwarded_to_router() {
        use crate::app_session::{ApplicationDescriptor, ApplicationSession};
        let profile = InputMappingProfile::from_json(PROFILE).unwrap();
        let mut app = ApplicationSession::new(ApplicationDescriptor::new("test-game", vec![UiMode::ConsoleGame]).unwrap());
        app.launch(UiMode::ConsoleGame).unwrap();
        let mut adapter = FakeInputAdapter::default();
        adapter.connect(device()).unwrap();
        adapter.input(DeviceId(1), Duration::from_millis(1), InputValue::Axis {
            axis_id: "STICK_LEFT_X".into(), value: 0.5,
        }).unwrap();
        let mut dispatcher = InputEventDispatcher::default();
        let mut sink = Sink::default();
        dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, Some(&app), &mut sink).unwrap();
        dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, Some(&app), &mut sink).unwrap();
        assert_eq!(dispatcher.dispatch_next(&mut adapter, &profile, UiMode::ConsoleGame, Some(&app), &mut sink), Ok(DispatchOutcome::InputMapped));
        assert_eq!(sink.application, 1);
    }
}
