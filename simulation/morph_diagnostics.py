"""Unified software diagnostics snapshot for MORPH prototype models."""

from simulation.app_sessions import ApplicationSessionManager, ApplicationState
from simulation.input_events import InputDeviceState, InputState
from simulation.morph_boot import MorphSystem
from simulation.ui_modes import UIModeController


def build_diagnostic_snapshot(
    system: MorphSystem,
    ui: UIModeController | None = None,
    application: ApplicationSessionManager | None = None,
    input_state: InputState | None = None,
) -> dict[str, object]:
    """Combine software-model status and report cross-layer inconsistencies.

    Warnings describe model contradictions only. They are not hardware alarms.
    """
    if not isinstance(system, MorphSystem):
        raise TypeError("Diagnostics require a MorphSystem")
    if ui is not None:
        if not isinstance(ui, UIModeController):
            raise TypeError("UI diagnostics require a UIModeController")
        if ui.system is not system:
            raise ValueError("UI controller belongs to a different MorphSystem")
    if application is not None:
        if not isinstance(application, ApplicationSessionManager):
            raise TypeError("Application diagnostics require an ApplicationSessionManager")
        if ui is None or application.ui is not ui:
            raise ValueError("Application manager must use the supplied UI controller")
    if input_state is not None and not isinstance(input_state, InputState):
        raise TypeError("Input diagnostics require an InputState")

    warnings: list[str] = []
    if ui is not None and ui.current_mode is not None and not system.interactive_ready:
        warnings.append("ui_mode_selected_without_interactive_readiness")

    if application is not None:
        if (
            application.state is ApplicationState.RUNNING
            and not system.interactive_ready
        ):
            warnings.append("application_running_without_interactive_readiness")
        if (
            application.state is ApplicationState.RUNNING
            and application.current_app is not None
            and ui.current_mode not in application.current_app.supported_modes
        ):
            warnings.append("application_running_in_unsupported_ui_mode")
        if (
            application.state is ApplicationState.RUNNING
            and application.current_app is not None
            and application.current_app.requires_high_performance
            and not system.high_performance_ready
        ):
            warnings.append("high_performance_application_without_thermal_readiness")

    if input_state is not None and system.interactive_ready:
        if input_state.status.state is not InputDeviceState.READY:
            warnings.append("input_device_not_ready")

    return {
        "system": system.diagnostics(),
        "ui": ui.diagnostics() if ui is not None else None,
        "application": (
            application.diagnostics() if application is not None else None
        ),
        "input": input_state.diagnostics() if input_state is not None else None,
        "warnings": warnings,
        "warning_count": len(warnings),
    }
