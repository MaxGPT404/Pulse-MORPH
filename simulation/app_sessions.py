"""Logical application-session lifecycle for MORPH UI.

This model does not spawn processes, manage windows, or preserve real app state.
"""

from dataclasses import dataclass
from enum import Enum

from simulation.ui_modes import UIMode, UIModeController


class ApplicationState(Enum):
    STOPPED = "stopped"
    RUNNING = "running"
    PAUSED = "paused"
    FAILED = "failed"


@dataclass(frozen=True)
class ApplicationDescriptor:
    app_id: str
    name: str
    supported_modes: frozenset[UIMode]
    requires_high_performance: bool = False

    def __post_init__(self) -> None:
        for field_name, value in (("ID", self.app_id), ("name", self.name)):
            if not isinstance(value, str):
                raise TypeError(f"Application {field_name} must be a string")
            if not value.strip():
                raise ValueError(f"Application {field_name} cannot be empty")
        if not isinstance(self.supported_modes, frozenset):
            raise TypeError("Supported modes must be a frozenset")
        if not self.supported_modes:
            raise ValueError("An application must support at least one UI mode")
        if any(not isinstance(mode, UIMode) for mode in self.supported_modes):
            raise ValueError("Supported modes must contain UIMode values")
        if not isinstance(self.requires_high_performance, bool):
            raise TypeError("High-performance requirement must be boolean")


@dataclass
class ApplicationSessionManager:
    """Tracks one foreground application session and its mode compatibility."""

    ui: UIModeController
    current_app: ApplicationDescriptor | None = None
    state: ApplicationState = ApplicationState.STOPPED
    last_error: str | None = None

    def __post_init__(self) -> None:
        if not isinstance(self.ui, UIModeController):
            raise TypeError("Application session manager requires a UIModeController")
        if not isinstance(self.state, ApplicationState):
            raise TypeError("Application state must be an ApplicationState")
        if self.current_app is not None and not isinstance(
            self.current_app, ApplicationDescriptor
        ):
            raise TypeError("Current app must be an ApplicationDescriptor or None")
        if self.last_error is not None and not isinstance(self.last_error, str):
            raise TypeError("Last error must be a string or None")
        if self.state in (
            ApplicationState.RUNNING, ApplicationState.PAUSED, ApplicationState.FAILED
        ) and self.current_app is None:
            raise ValueError("An active application state requires a current app")
        if self.state is ApplicationState.FAILED:
            if self.last_error is None or not self.last_error.strip():
                raise ValueError("A failed application state requires an error")
        elif self.last_error is not None:
            raise ValueError("Only a failed application state may retain an error")

    def _require_interactive(self) -> None:
        if not self.ui.can_switch:
            raise RuntimeError("Applications require an interactive-ready system")
        if self.ui.current_mode is None:
            raise RuntimeError("Select a UI mode before launching an application")

    def _require_compatible_mode(self, app: ApplicationDescriptor) -> None:
        if self.ui.current_mode not in app.supported_modes:
            raise RuntimeError(
                f"Application {app.app_id} does not support "
                f"mode {self.ui.current_mode.value}"
            )

    def _require_performance(self, app: ApplicationDescriptor) -> None:
        if app.requires_high_performance and not self.ui.system.high_performance_ready:
            raise RuntimeError("Application requires thermal management readiness")

    def launch(self, app: ApplicationDescriptor) -> None:
        if not isinstance(app, ApplicationDescriptor):
            raise TypeError("Application must be an ApplicationDescriptor")
        self._require_interactive()
        self._require_compatible_mode(app)
        self._require_performance(app)
        if self.state in (ApplicationState.RUNNING, ApplicationState.PAUSED):
            raise RuntimeError("An application session is already active")
        self.current_app = app
        self.state = ApplicationState.RUNNING
        self.last_error = None

    def pause(self) -> None:
        if self.state is not ApplicationState.RUNNING:
            raise RuntimeError("Only a running application can be paused")
        self.state = ApplicationState.PAUSED

    def resume(self) -> None:
        if self.state is not ApplicationState.PAUSED or self.current_app is None:
            raise RuntimeError("There is no paused application to resume")
        self._require_interactive()
        self._require_compatible_mode(self.current_app)
        self._require_performance(self.current_app)
        self.state = ApplicationState.RUNNING
        self.last_error = None

    def stop(self) -> bool:
        if self.state is ApplicationState.STOPPED:
            return False
        self.state = ApplicationState.STOPPED
        self.last_error = None
        return True

    def switch_mode(self) -> UIMode:
        target = self.ui.switch_mode()
        if (
            self.state is ApplicationState.RUNNING
            and self.current_app is not None
            and target not in self.current_app.supported_modes
        ):
            self.state = ApplicationState.PAUSED
        return target

    def mark_failed(self, error: str) -> None:
        if self.current_app is None or self.state not in (
            ApplicationState.RUNNING, ApplicationState.PAUSED
        ):
            raise RuntimeError("No active application session exists")
        if not isinstance(error, str) or not error.strip():
            raise ValueError("Failure reason must be a non-empty string")
        self.state = ApplicationState.FAILED
        self.last_error = error

    def diagnostics(self) -> dict[str, object]:
        return {
            "app_id": self.current_app.app_id if self.current_app else None,
            "app_name": self.current_app.name if self.current_app else None,
            "state": self.state.value,
            "supported_modes": (
                sorted(mode.value for mode in self.current_app.supported_modes)
                if self.current_app else []
            ),
            "requires_high_performance": (
                self.current_app.requires_high_performance
                if self.current_app else False
            ),
            "current_ui_mode": (
                self.ui.current_mode.value if self.ui.current_mode else None
            ),
            "last_error": self.last_error,
        }
