"""Mode-aware mapping from normalized controls to semantic MORPH actions.

This is a software model. It does not read hardware or dispatch OS events.
"""

from collections.abc import Mapping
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

        # Binding order has no semantic meaning; keep profiles canonical.
        object.__setattr__(
            self,
            "button_bindings",
            tuple(sorted(
                self.button_bindings,
                key=lambda item: (item.mode.value, item.input_id),
            )),
        )
        object.__setattr__(
            self,
            "axis_bindings",
            tuple(sorted(
                self.axis_bindings,
                key=lambda item: (item.mode.value, item.axis_id),
            )),
        )
        object.__setattr__(
            self,
            "trigger_bindings",
            tuple(sorted(
                self.trigger_bindings,
                key=lambda item: (item.mode.value, item.trigger_id),
            )),
        )

    @classmethod
    def from_dict(cls, data: Mapping[str, object]) -> "InputMappingProfile":
        """Load a strict version-1 JSON-compatible mapping profile."""
        if not isinstance(data, Mapping):
            raise TypeError("Input mapping profile data must be a mapping")
        if any(not isinstance(key, str) for key in data):
            raise TypeError("Input mapping profile field names must be strings")

        expected = {
            "schema_version", "profile_id", "name",
            "button_bindings", "axis_bindings", "trigger_bindings",
        }
        missing = expected - set(data)
        extra = set(data) - expected
        if missing:
            raise ValueError(
                f"Missing input mapping profile fields: {', '.join(sorted(missing))}"
            )
        if extra:
            raise ValueError(
                f"Unknown input mapping profile fields: {', '.join(sorted(extra))}"
            )

        version = data["schema_version"]
        if isinstance(version, bool) or not isinstance(version, int) or version != 1:
            raise ValueError("Unsupported input mapping schema version")

        def parse_mode(value: object) -> UIMode:
            if not isinstance(value, str):
                raise TypeError("Binding mode must be a string")
            try:
                return UIMode(value)
            except ValueError as error:
                raise ValueError(f"Unknown UI mode: {value}") from error

        def parse_bindings(
            field_name: str, expected_fields: set[str], factory
        ) -> tuple:
            records = data[field_name]
            if not isinstance(records, list):
                raise TypeError(f"{field_name} must be a list")
            parsed = []
            for index, record in enumerate(records):
                if not isinstance(record, Mapping):
                    raise TypeError(f"{field_name}[{index}] must be an object")
                if any(not isinstance(key, str) for key in record):
                    raise TypeError(f"{field_name}[{index}] field names must be strings")
                missing_fields = expected_fields - set(record)
                extra_fields = set(record) - expected_fields
                if missing_fields or extra_fields:
                    raise ValueError(
                        f"{field_name}[{index}] has invalid fields"
                    )
                values = dict(record)
                values["mode"] = parse_mode(values["mode"])
                parsed.append(factory(**values))
            return tuple(parsed)

        return cls(
            profile_id=data["profile_id"],
            name=data["name"],
            button_bindings=parse_bindings(
                "button_bindings",
                {"mode", "input_id", "action_id"},
                ButtonBinding,
            ),
            axis_bindings=parse_bindings(
                "axis_bindings",
                {"mode", "axis_id", "action_id", "invert"},
                AxisBinding,
            ),
            trigger_bindings=parse_bindings(
                "trigger_bindings",
                {"mode", "trigger_id", "action_id"},
                TriggerBinding,
            ),
        )

    def to_dict(self) -> dict[str, object]:
        """Return a stable JSON-compatible representation."""
        return {
            "schema_version": 1,
            "profile_id": self.profile_id,
            "name": self.name,
            "button_bindings": [
                {
                    "mode": binding.mode.value,
                    "input_id": binding.input_id,
                    "action_id": binding.action_id,
                }
                for binding in sorted(
                    self.button_bindings,
                    key=lambda item: (item.mode.value, item.input_id),
                )
            ],
            "axis_bindings": [
                {
                    "mode": binding.mode.value,
                    "axis_id": binding.axis_id,
                    "action_id": binding.action_id,
                    "invert": binding.invert,
                }
                for binding in sorted(
                    self.axis_bindings,
                    key=lambda item: (item.mode.value, item.axis_id),
                )
            ],
            "trigger_bindings": [
                {
                    "mode": binding.mode.value,
                    "trigger_id": binding.trigger_id,
                    "action_id": binding.action_id,
                }
                for binding in sorted(
                    self.trigger_bindings,
                    key=lambda item: (item.mode.value, item.trigger_id),
                )
            ],
        }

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
