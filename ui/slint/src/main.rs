use std::cell::Cell;
use std::rc::Rc;

// Эти контракты пока проверяются unit tests; реальные runtime-потребители ещё подключаются.
#[cfg_attr(not(test), allow(dead_code))]
mod action_router;
#[cfg_attr(not(test), allow(dead_code))]
mod app_session;
#[cfg_attr(not(test), allow(dead_code))]
mod input_mapping;
#[cfg_attr(not(test), allow(dead_code))]
mod input_adapter;
#[cfg_attr(not(test), allow(dead_code))]
mod input_transport;
#[cfg_attr(not(test), allow(dead_code))]
mod input_notifier;
#[cfg_attr(not(test), allow(dead_code))]
mod input_worker;
#[cfg_attr(not(test), allow(dead_code))]
mod input_event_processor;
#[cfg_attr(not(test), allow(dead_code))]
mod input_event_dispatcher;
#[cfg_attr(not(test), allow(dead_code))]
mod input_runtime;
#[cfg_attr(not(test), allow(dead_code))]
mod permission_broker;
mod mode;

use action_router::{route_semantic_event, ActionRoutingContext, ActionTarget};
use input_mapping::{InputMappingProfile, NormalizedInputEvent, SemanticInputEvent};
use mode::{dispatch_action, UiMode};

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let input_profile = InputMappingProfile::from_json(include_str!(
        "../../../hardware/input-mappings/morph-generic-example.json"
    ))
    .expect("Не удалось загрузить профиль ввода MORPH");
    window.set_profile_label(input_profile.profile_id.clone().into());

    let input_profile = Rc::new(input_profile);
    let profile_state = Rc::clone(&input_profile);
    let current_mode = Rc::new(Cell::new(UiMode::ConsoleGame));
    let mode_state = Rc::clone(&current_mode);
    let weak_window = window.as_weak();

    window.on_input_source_requested(move |input_id| {
        let active_mode = mode_state.get();
        let event = NormalizedInputEvent::Button {
            input_id: input_id.as_str(),
            pressed: true,
        };
        if let Ok(Some(semantic_event)) = profile_state.map_event(active_mode, event) {
            let context = ActionRoutingContext {
                mode: active_mode,
                foreground_application: None,
            };
            if let Ok(routed) = route_semantic_event(context, semantic_event) {
                if routed.target == ActionTarget::System {
                    if let SemanticInputEvent::Button {
                        action_id,
                        pressed: true,
                    } = routed.event
                    {
                        if let Ok(next_mode) = dispatch_action(active_mode, action_id) {
                            mode_state.set(next_mode);

                            if let Some(window) = weak_window.upgrade() {
                                window.set_mode_label(next_mode.label().into());
                            }
                        }
                    }
                }
            }
        }
    });

    window.run()
}
