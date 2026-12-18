use std::cell::Cell;
use std::rc::Rc;

mod mode;

use mode::{dispatch_action, UiMode};

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let current_mode = Rc::new(Cell::new(UiMode::ConsoleGame));
    let mode_state = Rc::clone(&current_mode);
    let weak_window = window.as_weak();

    window.on_semantic_action_requested(move |action_id| {
        if let Ok(next_mode) = dispatch_action(mode_state.get(), action_id.as_str()) {
            mode_state.set(next_mode);

            if let Some(window) = weak_window.upgrade() {
                window.set_mode_label(next_mode.label().into());
            }
        }
    });

    window.run()
}
