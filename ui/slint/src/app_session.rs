//! Minimal foreground application lifecycle used by the Rust input router.

use crate::mode::UiMode;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplicationSessionState {
    Stopped,
    Running,
    Paused,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationDescriptor {
    pub app_id: String,
    pub supported_modes: Vec<UiMode>,
}

impl ApplicationDescriptor {
    pub fn new(
        app_id: impl Into<String>,
        supported_modes: Vec<UiMode>,
    ) -> Result<Self, &'static str> {
        let app_id = app_id.into();
        if app_id.trim().is_empty() {
            return Err("Application ID must not be empty");
        }
        if supported_modes.is_empty() {
            return Err("Application must support at least one UI mode");
        }
        Ok(Self {
            app_id,
            supported_modes,
        })
    }

    pub fn supports(&self, mode: UiMode) -> bool {
        self.supported_modes.contains(&mode)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationSession {
    pub application: ApplicationDescriptor,
    pub state: ApplicationSessionState,
}

impl ApplicationSession {
    pub fn new(application: ApplicationDescriptor) -> Self {
        Self {
            application,
            state: ApplicationSessionState::Stopped,
        }
    }

    pub fn launch(&mut self, mode: UiMode) -> Result<(), &'static str> {
        if self.state != ApplicationSessionState::Stopped {
            return Err("Application session is already active");
        }
        if !self.application.supports(mode) {
            return Err("Application does not support the current UI mode");
        }
        self.state = ApplicationSessionState::Running;
        Ok(())
    }

    pub fn pause(&mut self) -> Result<(), &'static str> {
        if self.state != ApplicationSessionState::Running {
            return Err("Only a running application can be paused");
        }
        self.state = ApplicationSessionState::Paused;
        Ok(())
    }

    pub fn resume(&mut self, mode: UiMode) -> Result<(), &'static str> {
        if self.state != ApplicationSessionState::Paused {
            return Err("Only a paused application can be resumed");
        }
        if !self.application.supports(mode) {
            return Err("Application does not support the current UI mode");
        }
        self.state = ApplicationSessionState::Running;
        Ok(())
    }

    pub fn stop(&mut self) -> bool {
        if self.state == ApplicationSessionState::Stopped {
            return false;
        }
        self.state = ApplicationSessionState::Stopped;
        true
    }

    pub fn is_foreground_running_in(&self, mode: UiMode) -> bool {
        self.state == ApplicationSessionState::Running
            && self.application.supports(mode)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ApplicationDescriptor, ApplicationSession, ApplicationSessionState,
    };
    use crate::mode::UiMode;

    fn game_session() -> ApplicationSession {
        ApplicationSession::new(
            ApplicationDescriptor::new(
                "test-game",
                vec![UiMode::ConsoleGame],
            )
            .unwrap(),
        )
    }

    #[test]
    fn application_launch_requires_supported_mode() {
        let mut session = game_session();
        assert_eq!(
            session.launch(UiMode::Computer),
            Err("Application does not support the current UI mode")
        );
        assert_eq!(session.state, ApplicationSessionState::Stopped);
        assert!(session.launch(UiMode::ConsoleGame).is_ok());
    }

    #[test]
    fn pause_resume_and_stop_follow_valid_transitions() {
        let mut session = game_session();
        session.launch(UiMode::ConsoleGame).unwrap();
        session.pause().unwrap();
        assert_eq!(session.state, ApplicationSessionState::Paused);
        session.resume(UiMode::ConsoleGame).unwrap();
        assert_eq!(session.state, ApplicationSessionState::Running);
        assert!(session.stop());
        assert!(!session.stop());
    }

    #[test]
    fn paused_or_wrong_mode_session_is_not_foreground_active() {
        let mut session = game_session();
        assert!(!session.is_foreground_running_in(UiMode::ConsoleGame));
        session.launch(UiMode::ConsoleGame).unwrap();
        assert!(session.is_foreground_running_in(UiMode::ConsoleGame));
        assert!(!session.is_foreground_running_in(UiMode::Computer));
        session.pause().unwrap();
        assert!(!session.is_foreground_running_in(UiMode::ConsoleGame));
    }

    #[test]
    fn cross_mode_application_remains_valid_in_both_modes() {
        let mut session = ApplicationSession::new(
            ApplicationDescriptor::new(
                "cross-mode",
                vec![UiMode::ConsoleGame, UiMode::Computer],
            )
            .unwrap(),
        );
        session.launch(UiMode::ConsoleGame).unwrap();
        assert!(session.is_foreground_running_in(UiMode::Computer));
    }

    #[test]
    fn invalid_descriptors_are_rejected() {
        assert!(ApplicationDescriptor::new(" ", vec![UiMode::Computer]).is_err());
        assert!(ApplicationDescriptor::new("app", vec![]).is_err());
    }
}
