use std::cell::Cell;
use std::rc::Rc;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let is_computer_mode = Rc::new(Cell::new(false));
    let mode_state = Rc::clone(&is_computer_mode);
    let weak_window = window.as_weak();

    window.on_switch_mode_requested(move || {
        let next_is_computer = !mode_state.get();
        mode_state.set(next_is_computer);

        if let Some(window) = weak_window.upgrade() {
            let label = if next_is_computer {
                "COMPUTER"
            } else {
                "CONSOLE / GAME"
            };
            window.set_mode_label(label.into());
        }
    });

    window.run()
}
