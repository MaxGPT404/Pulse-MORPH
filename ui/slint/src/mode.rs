use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SemanticAction {
    SwitchMode,
}

impl TryFrom<&str> for SemanticAction {
    type Error = &'static str;

    fn try_from(action_id: &str) -> Result<Self, Self::Error> {
        match action_id {
            "system.switch_mode" => Ok(Self::SwitchMode),
            _ => Err("Unknown semantic action"),
        }
    }
}

pub fn dispatch_action(
    current_mode: UiMode,
    action_id: &str,
) -> Result<UiMode, &'static str> {
    match SemanticAction::try_from(action_id)? {
        SemanticAction::SwitchMode => Ok(current_mode.toggle()),
    }
}

#[cfg(test)]
mod tests {
    use super::{dispatch_action, SemanticAction, UiMode};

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

    #[test]
    fn semantic_switch_action_changes_mode() {
        assert_eq!(
            dispatch_action(UiMode::ConsoleGame, "system.switch_mode"),
            Ok(UiMode::Computer)
        );
        assert_eq!(
            dispatch_action(UiMode::Computer, "system.switch_mode"),
            Ok(UiMode::ConsoleGame)
        );
    }

    #[test]
    fn unknown_semantic_actions_are_rejected() {
        assert_eq!(
            SemanticAction::try_from("system.shutdown"),
            Err("Unknown semantic action")
        );
        assert_eq!(
            dispatch_action(UiMode::Computer, "ui.confirm"),
            Err("Unknown semantic action")
        );
    }
}
