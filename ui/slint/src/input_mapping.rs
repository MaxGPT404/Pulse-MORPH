"""Strict Rust-side loader for versioned MORPH input mapping profiles."""

use crate::mode::UiMode;
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputMappingProfile {
    schema_version: u32,
    pub profile_id: String,
    pub name: String,
    pub button_bindings: Vec<ButtonBinding>,
    pub axis_bindings: Vec<AxisBinding>,
    pub trigger_bindings: Vec<TriggerBinding>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonBinding {
    pub mode: UiMode,
    pub input_id: String,
    pub action_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxisBinding {
    pub mode: UiMode,
    pub axis_id: String,
    pub action_id: String,
    pub invert: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggerBinding {
    pub mode: UiMode,
    pub trigger_id: String,
    pub action_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NormalizedInputEvent<'a> {
    Button { input_id: &'a str, pressed: bool },
    Axis { axis_id: &'a str, value: f32 },
    Trigger { trigger_id: &'a str, value: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SemanticInputEvent<'a> {
    Button { action_id: &'a str, pressed: bool },
    Axis { action_id: &'a str, value: f32 },
    Trigger { action_id: &'a str, value: f32 },
}

pub trait SemanticActionSink {
    fn on_button(&mut self, action_id: &str, pressed: bool);
    fn on_axis(&mut self, action_id: &str, value: f32);
    fn on_trigger(&mut self, action_id: &str, value: f32);
}

pub fn dispatch_semantic_event<S: SemanticActionSink>(
    sink: &mut S,
    event: SemanticInputEvent<'_>,
) {
    match event {
        SemanticInputEvent::Button { action_id, pressed } => {
            sink.on_button(action_id, pressed);
        }
        SemanticInputEvent::Axis { action_id, value } => {
            sink.on_axis(action_id, value);
        }
        SemanticInputEvent::Trigger { action_id, value } => {
            sink.on_trigger(action_id, value);
        }
    }
}

impl InputMappingProfile {
    pub fn button_action(&self, mode: UiMode, input_id: &str) -> Option<&str> {
        self.button_bindings
            .iter()
            .find(|binding| binding.mode == mode && binding.input_id == input_id)
            .map(|binding| binding.action_id.as_str())
    }

    pub fn axis_action(
        &self,
        mode: UiMode,
        axis_id: &str,
    ) -> Option<(&str, bool)> {
        self.axis_bindings
            .iter()
            .find(|binding| binding.mode == mode && binding.axis_id == axis_id)
            .map(|binding| (binding.action_id.as_str(), binding.invert))
    }

    pub fn trigger_action(&self, mode: UiMode, trigger_id: &str) -> Option<&str> {
        self.trigger_bindings
            .iter()
            .find(|binding| binding.mode == mode && binding.trigger_id == trigger_id)
            .map(|binding| binding.action_id.as_str())
    }

    pub fn map_event<'a>(
        &'a self,
        mode: UiMode,
        event: NormalizedInputEvent<'_>,
    ) -> Result<Option<SemanticInputEvent<'a>>, &'static str> {
        match event {
            NormalizedInputEvent::Button { input_id, pressed } => {
                if input_id.trim().is_empty() {
                    return Err("Button input ID must not be empty");
                }
                Ok(self.button_action(mode, input_id).map(|action_id| {
                    SemanticInputEvent::Button { action_id, pressed }
                }))
            }
            NormalizedInputEvent::Axis { axis_id, value } => {
                if axis_id.trim().is_empty() {
                    return Err("Axis input ID must not be empty");
                }
                if !value.is_finite() || !(-1.0..=1.0).contains(&value) {
                    return Err("Axis value must be finite and between -1.0 and 1.0");
                }
                Ok(self.axis_action(mode, axis_id).map(|(action_id, invert)| {
                    SemanticInputEvent::Axis {
                        action_id,
                        value: if invert { -value } else { value },
                    }
                }))
            }
            NormalizedInputEvent::Trigger { trigger_id, value } => {
                if trigger_id.trim().is_empty() {
                    return Err("Trigger input ID must not be empty");
                }
                if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                    return Err("Trigger value must be finite and between 0.0 and 1.0");
                }
                Ok(self.trigger_action(mode, trigger_id).map(|action_id| {
                    SemanticInputEvent::Trigger { action_id, value }
                }))
            }
        }
    }

    pub fn from_json(source: &str) -> Result<Self, String> {
        let profile: Self = serde_json::from_str(source)
            .map_err(|error| format!("Invalid input mapping JSON: {error}"))?;
        profile.validate()?;
        Ok(profile)
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("Unsupported input mapping schema version".into());
        }
        if self.profile_id.trim().is_empty() || self.name.trim().is_empty() {
            return Err("Input mapping profile ID and name must not be empty".into());
        }

        let mut button_sources = HashSet::new();
        for binding in &self.button_bindings {
            if binding.input_id.trim().is_empty() || binding.action_id.trim().is_empty() {
                return Err("Button input and action IDs must not be empty".into());
            }
            if !button_sources.insert((binding.mode, binding.input_id.as_str())) {
                return Err("Duplicate button source in one UI mode".into());
            }
        }

        let mut axis_sources = HashSet::new();
        let mut axis_actions = HashSet::new();
        for binding in &self.axis_bindings {
            if binding.axis_id.trim().is_empty() || binding.action_id.trim().is_empty() {
                return Err("Axis source and action IDs must not be empty".into());
            }
            if !axis_sources.insert((binding.mode, binding.axis_id.as_str())) {
                return Err("Duplicate axis source in one UI mode".into());
            }
            if !axis_actions.insert((binding.mode, binding.action_id.as_str())) {
                return Err("Duplicate axis action in one UI mode".into());
            }
        }

        let mut trigger_sources = HashSet::new();
        let mut trigger_actions = HashSet::new();
        for binding in &self.trigger_bindings {
            if binding.trigger_id.trim().is_empty()
                || binding.action_id.trim().is_empty()
            {
                return Err("Trigger source and action IDs must not be empty".into());
            }
            if !trigger_sources.insert((binding.mode, binding.trigger_id.as_str())) {
                return Err("Duplicate trigger source in one UI mode".into());
            }
            if !trigger_actions.insert((binding.mode, binding.action_id.as_str())) {
                return Err("Duplicate trigger action in one UI mode".into());
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        dispatch_semantic_event, InputMappingProfile, NormalizedInputEvent,
        SemanticActionSink, SemanticInputEvent,
    };

    const EXAMPLE: &str =
        include_str!("../../../hardware/input-mappings/morph-generic-example.json");

    #[test]
    fn repository_example_profile_loads() {
        let profile = InputMappingProfile::from_json(EXAMPLE).unwrap();
        assert_eq!(profile.profile_id, "morph-generic-example");
        assert_eq!(profile.button_bindings.len(), 2);
        assert_eq!(profile.axis_bindings.len(), 2);
    }

    #[test]
    fn menu_input_maps_to_mode_switch_in_both_modes() {
        let profile = InputMappingProfile::from_json(EXAMPLE).unwrap();
        assert_eq!(
            profile.button_action(
                crate::mode::UiMode::ConsoleGame, "BTN_MENU"
            ),
            Some("system.switch_mode")
        );
        assert_eq!(
            profile.button_action(
                crate::mode::UiMode::Computer, "BTN_MENU"
            ),
            Some("system.switch_mode")
        );
    }

    #[test]
    fn unknown_button_has_no_action() {
        let profile = InputMappingProfile::from_json(EXAMPLE).unwrap();
        assert_eq!(
            profile.button_action(crate::mode::UiMode::ConsoleGame, "UNKNOWN"),
            None
        );
    }

    #[test]
    fn axis_and_trigger_sources_resolve_to_semantic_actions() {
        let profile = InputMappingProfile::from_json(EXAMPLE).unwrap();
        assert_eq!(
            profile.axis_action(crate::mode::UiMode::ConsoleGame, "STICK_LEFT_X"),
            Some(("game.move_x", false))
        );
        assert_eq!(
            profile.axis_action(crate::mode::UiMode::Computer, "STICK_LEFT_X"),
            Some(("pointer.move_x", true))
        );
        assert_eq!(
            profile.trigger_action(
                crate::mode::UiMode::ConsoleGame, "TRIGGER_LEFT"
            ),
            Some("game.aim")
        );
        assert_eq!(
            profile.trigger_action(
                crate::mode::UiMode::Computer, "TRIGGER_LEFT"
            ),
            Some("pointer.pressure")
        );
    }

    #[test]
    fn normalized_button_events_preserve_press_and_release() {
        let profile = InputMappingProfile::from_json(EXAMPLE).unwrap();
        assert_eq!(
            profile.map_event(
                crate::mode::UiMode::ConsoleGame,
                NormalizedInputEvent::Button {
                    input_id: "BTN_MENU",
                    pressed: true,
                },
            ),
            Ok(Some(SemanticInputEvent::Button {
                action_id: "system.switch_mode",
                pressed: true,
            }))
        );
        assert_eq!(
            profile.map_event(
                crate::mode::UiMode::Computer,
                NormalizedInputEvent::Button {
                    input_id: "BTN_MENU",
                    pressed: false,
                },
            ),
            Ok(Some(SemanticInputEvent::Button {
                action_id: "system.switch_mode",
                pressed: false,
            }))
        );
    }

    #[test]
    fn normalized_axis_and_trigger_events_are_mapped() {
        let profile = InputMappingProfile::from_json(EXAMPLE).unwrap();
        assert_eq!(
            profile.map_event(
                crate::mode::UiMode::ConsoleGame,
                NormalizedInputEvent::Axis {
                    axis_id: "STICK_LEFT_X",
                    value: 0.5,
                },
            ),
            Ok(Some(SemanticInputEvent::Axis {
                action_id: "game.move_x",
                value: 0.5,
            }))
        );
        assert_eq!(
            profile.map_event(
                crate::mode::UiMode::Computer,
                NormalizedInputEvent::Axis {
                    axis_id: "STICK_LEFT_X",
                    value: 0.5,
                },
            ),
            Ok(Some(SemanticInputEvent::Axis {
                action_id: "pointer.move_x",
                value: -0.5,
            }))
        );
        assert_eq!(
            profile.map_event(
                crate::mode::UiMode::Computer,
                NormalizedInputEvent::Trigger {
                    trigger_id: "TRIGGER_LEFT",
                    value: 0.75,
                },
            ),
            Ok(Some(SemanticInputEvent::Trigger {
                action_id: "pointer.pressure",
                value: 0.75,
            }))
        );
    }

    #[test]
    fn normalized_events_reject_invalid_ranges_and_unknown_sources() {
        let profile = InputMappingProfile::from_json(EXAMPLE).unwrap();
        assert!(profile.map_event(
            crate::mode::UiMode::ConsoleGame,
            NormalizedInputEvent::Axis { axis_id: "STICK_LEFT_X", value: f32::NAN }
        ).is_err());
        assert!(profile.map_event(
            crate::mode::UiMode::ConsoleGame,
            NormalizedInputEvent::Trigger { trigger_id: "TRIGGER_LEFT", value: 1.1 }
        ).is_err());
        assert_eq!(
            profile.map_event(
                crate::mode::UiMode::ConsoleGame,
                NormalizedInputEvent::Button { input_id: "UNKNOWN", pressed: true }
            ),
            Ok(None)
        );
    }

    #[derive(Debug, PartialEq)]
    enum ReceivedAction {
        Button(String, bool),
        Axis(String, f32),
        Trigger(String, f32),
    }

    #[derive(Default)]
    struct RecordingSink(Vec<ReceivedAction>);

    impl SemanticActionSink for RecordingSink {
        fn on_button(&mut self, action_id: &str, pressed: bool) {
            self.0.push(ReceivedAction::Button(action_id.into(), pressed));
        }

        fn on_axis(&mut self, action_id: &str, value: f32) {
            self.0.push(ReceivedAction::Axis(action_id.into(), value));
        }

        fn on_trigger(&mut self, action_id: &str, value: f32) {
            self.0.push(ReceivedAction::Trigger(action_id.into(), value));
        }
    }

    #[test]
    fn semantic_events_are_delivered_to_an_abstract_consumer() {
        let mut sink = RecordingSink::default();
        dispatch_semantic_event(
            &mut sink,
            SemanticInputEvent::Button {
                action_id: "ui.confirm",
                pressed: true,
            },
        );
        dispatch_semantic_event(
            &mut sink,
            SemanticInputEvent::Axis {
                action_id: "game.move_x",
                value: -0.25,
            },
        );
        dispatch_semantic_event(
            &mut sink,
            SemanticInputEvent::Trigger {
                action_id: "game.aim",
                value: 0.8,
            },
        );

        assert_eq!(
            sink.0,
            vec![
                ReceivedAction::Button("ui.confirm".into(), true),
                ReceivedAction::Axis("game.move_x".into(), -0.25),
                ReceivedAction::Trigger("game.aim".into(), 0.8),
            ]
        );
    }

    #[test]
    fn unsupported_schema_version_is_rejected() {
        let mut value: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
        value["schema_version"] = serde_json::json!(2);
        let source = serde_json::to_string(&value).unwrap();
        assert!(InputMappingProfile::from_json(&source)
            .unwrap_err()
            .contains("schema version"));
    }

    #[test]
    fn duplicate_button_source_is_rejected() {
        let mut value: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
        let first = value["button_bindings"][0].clone();
        value["button_bindings"]
            .as_array_mut()
            .unwrap()
            .push(first);
        let source = serde_json::to_string(&value).unwrap();
        assert!(InputMappingProfile::from_json(&source)
            .unwrap_err()
            .contains("Duplicate button source"));
    }

    #[test]
    fn unknown_profile_fields_are_rejected() {
        let mut value: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
        value["unexpected"] = serde_json::json!(true);
        let source = serde_json::to_string(&value).unwrap();
        assert!(InputMappingProfile::from_json(&source).is_err());
    }
}
