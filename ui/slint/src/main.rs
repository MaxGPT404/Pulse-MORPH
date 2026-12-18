use std::cell::Cell;
use std::rc::Rc;

mod mode;

use mode::UiMode;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let current_mode = Rc::new(Cell::new(UiMode::ConsoleGame));
    let mode_state = Rc::clone(&current_mode);
    let weak_window = window.as_weak();

    window.on_switch_mode_requested(move || {
        let next_mode = mode_state.get().toggle();
        mode_state.set(next_mode);

        if let Some(window) = weak_window.upgrade() {
            window.set_mode_label(next_mode.label().into());
        }
    });

    window.run()
}
