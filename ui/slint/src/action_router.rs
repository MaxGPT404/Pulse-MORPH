//! Mode-aware routing from semantic input actions to MORPH consumers.

use crate::app_session::{ApplicationSession, ApplicationSessionState};
use crate::input_mapping::SemanticInputEvent;
use crate::mode::UiMode;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionTarget {
    System,
    Shell,
    ForegroundApplication,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActionRoutingContext<'a> {
    pub mode: UiMode,
    pub foreground_application: Option<&'a ApplicationSession>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoutedSemanticEvent<'a> {
    pub target: ActionTarget,
    pub event: SemanticInputEvent<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoutingError {
    UnknownAction,
    WrongMode,
    NoForegroundApplication,
}

pub trait RoutedActionSink {
    fn on_system_event(&mut self, event: SemanticInputEvent<'_>);
    fn on_shell_event(&mut self, event: SemanticInputEvent<'_>);
    fn on_application_event(&mut self, event: SemanticInputEvent<'_>);
}

pub fn route_semantic_event<'a>(
    context: ActionRoutingContext<'_>,
    event: SemanticInputEvent<'a>,
) -> Result<RoutedSemanticEvent<'a>, RoutingError> {
    let action_id = match event {
        SemanticInputEvent::Button { action_id, .. }
        | SemanticInputEvent::Axis { action_id, .. }
        | SemanticInputEvent::Trigger { action_id, .. } => action_id,
    };

    let target = match action_id {
        "system.switch_mode" => ActionTarget::System,
        "ui.confirm" | "ui.enter" => ActionTarget::Shell,
        "game.move_x" | "game.aim" => {
            if context.mode != UiMode::ConsoleGame {
                return Err(RoutingError::WrongMode);
            }
            if !context.foreground_application.is_some_and(|session| session.state == ApplicationSessionState::Running && session.application.supports(context.mode)) {
                return Err(RoutingError::NoForegroundApplication);
            }
            ActionTarget::ForegroundApplication
        }
        "pointer.move_x" | "pointer.pressure" => {
            if context.mode != UiMode::Computer {
                return Err(RoutingError::WrongMode);
            }
            if !context.foreground_application.is_some_and(|session| session.state == ApplicationSessionState::Running && session.application.supports(context.mode)) {
                return Err(RoutingError::NoForegroundApplication);
            }
            ActionTarget::ForegroundApplication
        }
        _ => return Err(RoutingError::UnknownAction),
    };

    Ok(RoutedSemanticEvent { target, event })
}

pub fn dispatch_routed_event<S: RoutedActionSink>(
    sink: &mut S,
    routed: RoutedSemanticEvent<'_>,
) {
    match routed.target {
        ActionTarget::System => sink.on_system_event(routed.event),
        ActionTarget::Shell => sink.on_shell_event(routed.event),
        ActionTarget::ForegroundApplication => sink.on_application_event(routed.event),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        dispatch_routed_event, route_semantic_event, ActionRoutingContext, ActionTarget,
        RoutedActionSink, RoutedSemanticEvent, RoutingError,
    };
    use crate::app_session::{ApplicationDescriptor, ApplicationSession, ApplicationSessionState};
    use crate::input_mapping::SemanticInputEvent;
    use crate::mode::UiMode;

    fn context(mode: UiMode, active: bool) -> ActionRoutingContext<'static> {
        let application = if active {
            Some(Box::leak(Box::new(ApplicationSession {
                application: ApplicationDescriptor {
                    app_id: "test-app".into(),
                    supported_modes: vec![UiMode::ConsoleGame, UiMode::Computer],
                },
                state: ApplicationSessionState::Running,
            })) as &'static ApplicationSession)
        } else { None };
        ActionRoutingContext { mode, foreground_application: application }
    }
    #[test]
    fn system_and_shell_actions_have_dedicated_targets() {
        assert_eq!(
            route_semantic_event(
                context(UiMode::ConsoleGame, false),
                SemanticInputEvent::Button {
                    action_id: "system.switch_mode",
                    pressed: true,
                },
            )
            .unwrap()
            .target,
            ActionTarget::System
        );
        assert_eq!(
            route_semantic_event(
                context(UiMode::Computer, false),
                SemanticInputEvent::Button {
                    action_id: "ui.confirm",
                    pressed: true,
                },
            )
            .unwrap()
            .target,
            ActionTarget::Shell
        );
    }

    #[test]
    fn game_actions_require_console_mode_and_foreground_application() {
        let event = SemanticInputEvent::Axis {
            action_id: "game.move_x",
            value: 0.5,
        };
        assert_eq!(
            route_semantic_event(context(UiMode::ConsoleGame, true), event)
                .unwrap()
                .target,
            ActionTarget::ForegroundApplication
        );
        assert_eq!(
            route_semantic_event(context(UiMode::Computer, true), event),
            Err(RoutingError::WrongMode)
        );
        assert_eq!(
            route_semantic_event(context(UiMode::ConsoleGame, false), event),
            Err(RoutingError::NoForegroundApplication)
        );
    }

    #[test]
    fn pointer_actions_require_computer_mode_and_foreground_application() {
        let event = SemanticInputEvent::Axis {
            action_id: "pointer.move_x",
            value: -0.25,
        };
        assert_eq!(
            route_semantic_event(context(UiMode::Computer, true), event)
                .unwrap()
                .target,
            ActionTarget::ForegroundApplication
        );
        assert_eq!(
            route_semantic_event(context(UiMode::ConsoleGame, true), event),
            Err(RoutingError::WrongMode)
        );
        assert_eq!(
            route_semantic_event(context(UiMode::Computer, false), event),
            Err(RoutingError::NoForegroundApplication)
        );
    }

    #[test]
    fn unknown_actions_are_rejected() {
        assert_eq!(
            route_semantic_event(
                context(UiMode::ConsoleGame, true),
                SemanticInputEvent::Button {
                    action_id: "system.shutdown",
                    pressed: true,
                },
            ),
            Err(RoutingError::UnknownAction)
        );
    }

    #[derive(Default, Debug, PartialEq)]
    struct RecordingSink {
        system: usize,
        shell: usize,
        application: usize,
    }

    impl RoutedActionSink for RecordingSink {
        fn on_system_event(&mut self, _event: SemanticInputEvent<'_>) {
            self.system += 1;
        }

        fn on_shell_event(&mut self, _event: SemanticInputEvent<'_>) {
            self.shell += 1;
        }

        fn on_application_event(&mut self, _event: SemanticInputEvent<'_>) {
            self.application += 1;
        }
    }

    #[test]
    fn dispatcher_calls_only_the_selected_consumer() {
        let mut sink = RecordingSink::default();
        dispatch_routed_event(
            &mut sink,
            RoutedSemanticEvent {
                target: ActionTarget::Shell,
                event: SemanticInputEvent::Button {
                    action_id: "ui.confirm",
                    pressed: true,
                },
            },
        );
        assert_eq!(
            sink,
            RecordingSink {
                system: 0,
                shell: 1,
                application: 0,
            }
        );
    }
}
