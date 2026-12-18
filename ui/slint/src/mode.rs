#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiMode {
    ConsoleGame,
    Computer,
}

impl UiMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::ConsoleGame => Self::Computer,
            Self::Computer => Self::ConsoleGame,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ConsoleGame => "CONSOLE / GAME",
            Self::Computer => "COMPUTER",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::UiMode;

    #[test]
    fn mode_toggle_moves_in_both_directions() {
        assert_eq!(UiMode::ConsoleGame.toggle(), UiMode::Computer);
        assert_eq!(UiMode::Computer.toggle(), UiMode::ConsoleGame);
    }

    #[test]
    fn labels_match_the_public_mode_names() {
        assert_eq!(UiMode::ConsoleGame.label(), "CONSOLE / GAME");
        assert_eq!(UiMode::Computer.label(), "COMPUTER");
    }

    #[test]
    fn toggling_twice_returns_to_the_initial_mode() {
        let initial = UiMode::ConsoleGame;
        assert_eq!(initial.toggle().toggle(), initial);
    }
}
