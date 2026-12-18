"""Mode-aware mapping from normalized controls to semantic MORPH actions.

This is a software model. It does not read hardware or dispatch OS events.
"""

from dataclasses import dataclass

from simulation.input_events import InputDeviceState, InputState
from simulation.ui_modes import UIMode


def _validate_identifier(value: str, name: str) -> None:
    if not isinstance(value, str):
        raise TypeError(f"{name} must be a string")
    if not value.strip():
        raise ValueError(f"{name} cannot be empty")


def _validate_mode(mode: UIMode) -> None:
    if not isinstance(mode, UIMode):
        raise TypeError("Binding mode must be a UIMode value")


@dataclass(frozen=True)
class ButtonBinding:
    mode: UIMode
    input_id: str
    action_id: str

    def __post_init__(self) -> None:
        _validate_mode(self.mode)
        _validate_identifier(self.input_id, "Input ID")
        _validate_identifier(self.action_id, "Action ID")


@dataclass(frozen=True)
class AxisBinding:
    mode: UIMode
    axis_id: str
    action_id: str
    invert: bool = False

    def __post_init__(self) -> None:
        _validate_mode(self.mode)
        _validate_identifier(self.axis_id, "Axis ID")
        _validate_identifier(self.action_id, "Action ID")
        if not isinstance(self.invert, bool):
            raise TypeError("Axis inversion flag must be boolean")


@dataclass(frozen=True)
class TriggerBinding:
    mode: UIMode
    trigger_id: str
    action_id: str

    def __post_init__(self) -> None:
        _validate_mode(self.mode)
        _validate_identifier(self.trigger_id, "Trigger ID")
        _validate_identifier(self.action_id, "Action ID")


@dataclass(frozen=True)
class InputMappingProfile:
    profile_id: str
    name: str
    button_bindings: tuple[ButtonBinding, ...] = ()
    axis_bindings: tuple[AxisBinding, ...] = ()
    trigger_bindings: tuple[TriggerBinding, ...] = ()

    def __post_init__(self) -> None:
        _validate_identifier(self.profile_id, "Mapping profile ID")
        _validate_identifier(self.name, "Mapping profile name")

        collections = (
            ("button", self.button_bindings, ButtonBinding, "input_id"),
            ("axis", self.axis_bindings, AxisBinding, "axis_id"),
            ("trigger", self.trigger_bindings, TriggerBinding, "trigger_id"),
        )
        for label, bindings, expected_type, source_field in collections:
            if not isinstance(bindings, tuple):
                raise TypeError(f"{label.title()} bindings must be a tuple")
            if any(not isinstance(binding, expected_type) for binding in bindings):
                raise TypeError(
                    f"{label.title()} bindings must contain {expected_type.__name__} values"
                )
            sources = [
                (binding.mode, getattr(binding, source_field))
                for binding in bindings
            ]
            if len(sources) != len(set(sources)):
                raise ValueError(
                    f"Duplicate {label} source binding in the same UI mode"
                )

        for label, bindings in (
            ("axis", self.axis_bindings),
            ("trigger", self.trigger_bindings),
        ):
            destinations = [
                (binding.mode, binding.action_id) for binding in bindings
            ]
            if len(destinations) != len(set(destinations)):
                raise ValueError(
                    f"Duplicate {label} action binding in the same UI mode"
                )

    def map_state(self, mode: UIMode, input_state: InputState) -> dict[str, object]:
        """Translate one READY input snapshot into semantic action values.

        Multiple buttons may feed the same action; the result is logical OR.
        Axis and trigger destinations are one-to-one within a mode.
        """
        _validate_mode(mode)
        if not isinstance(input_state, InputState):
            raise TypeError("Input mapping requires an InputState")
        if input_state.status.state is not InputDeviceState.READY:
            raise RuntimeError("Input mapping requires a READY input device")

        buttons: dict[str, bool] = {}
        axes: dict[str, float] = {}
        triggers: dict[str, float] = {}

        for binding in self.button_bindings:
            if binding.mode is mode:
                buttons.setdefault(binding.action_id, False)
                buttons[binding.action_id] = (
                    buttons[binding.action_id]
                    or input_state.buttons.get(binding.input_id, False)
                )

        for binding in self.axis_bindings:
            if binding.mode is mode:
                value = input_state.axes.get(binding.axis_id, 0.0)
                axes[binding.action_id] = -value if binding.invert else value

        for binding in self.trigger_bindings:
            if binding.mode is mode:
                triggers[binding.action_id] = input_state.triggers.get(
                    binding.trigger_id, 0.0
                )

        return {
            "profile_id": self.profile_id,
            "mode": mode.value,
            "buttons": dict(sorted(buttons.items())),
            "axes": dict(sorted(axes.items())),
            "triggers": dict(sorted(triggers.items())),
        }
