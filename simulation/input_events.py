"""Software model of normalized UI Board input events.

This module models event data and configurable input filtering only. It does
not read GPIO, USB HID, a microcontroller, or any physical input device.
"""

from dataclasses import dataclass, field
from enum import Enum
import math


def _validate_non_negative_integer(value: int, name: str) -> None:
    if isinstance(value, bool) or not isinstance(value, int):
        raise TypeError(f"{name} must be an integer")
    if value < 0:
        raise ValueError(f"{name} cannot be negative")


class InputDeviceState(Enum):
    """CONNECTED means detected; READY means events may be accepted."""

    DISCONNECTED = "disconnected"
    CONNECTED = "connected"
    READY = "ready"
    ERROR = "error"


@dataclass(frozen=True)
class ButtonEvent:
    button_id: str
    pressed: bool
    timestamp_ms: int

    def __post_init__(self) -> None:
        if not isinstance(self.button_id, str):
            raise TypeError("Button ID must be a string")
        if not self.button_id.strip():
            raise ValueError("Button ID cannot be empty")
        if not isinstance(self.pressed, bool):
            raise TypeError("Button state must be boolean")
        _validate_non_negative_integer(self.timestamp_ms, "Event timestamp")


@dataclass(frozen=True)
class AxisEvent:
    axis_id: str
    value: float
    timestamp_ms: int

    def __post_init__(self) -> None:
        if not isinstance(self.axis_id, str):
            raise TypeError("Axis ID must be a string")
        if not self.axis_id.strip():
            raise ValueError("Axis ID cannot be empty")
        if isinstance(self.value, bool) or not isinstance(self.value, (int, float)):
            raise TypeError("Axis value must be numeric")
        if not math.isfinite(self.value) or not -1.0 <= self.value <= 1.0:
            raise ValueError("Axis value must be finite and between -1.0 and 1.0")
        _validate_non_negative_integer(self.timestamp_ms, "Event timestamp")


@dataclass(frozen=True)
class TriggerEvent:
    trigger_id: str
    value: float
    timestamp_ms: int

    def __post_init__(self) -> None:
        if not isinstance(self.trigger_id, str):
            raise TypeError("Trigger ID must be a string")
        if not self.trigger_id.strip():
            raise ValueError("Trigger ID cannot be empty")
        if isinstance(self.value, bool) or not isinstance(self.value, (int, float)):
            raise TypeError("Trigger value must be numeric")
        if not math.isfinite(self.value) or not 0.0 <= self.value <= 1.0:
            raise ValueError("Trigger value must be finite and between 0.0 and 1.0")
        _validate_non_negative_integer(self.timestamp_ms, "Event timestamp")


@dataclass(frozen=True)
class InputDeviceStatus:
    state: InputDeviceState
    error_code: str | None = None
    message: str | None = None

    def __post_init__(self) -> None:
        if not isinstance(self.state, InputDeviceState):
            raise TypeError("Input device state must be an InputDeviceState")
        if self.error_code is not None and not isinstance(self.error_code, str):
            raise TypeError("Error code must be a string or None")
        if self.message is not None and not isinstance(self.message, str):
            raise TypeError("Status message must be a string or None")
        if self.state is InputDeviceState.ERROR and not (
            isinstance(self.error_code, str) and self.error_code.strip()
        ):
            raise ValueError("Error state requires an error code")


@dataclass
class InputState:
    """Tracks logical controls and applies configurable software filtering."""

    debounce_ms: int = 20
    deadzone: float = 0.08
    min_axis_interval_ms: int = 0
    min_trigger_interval_ms: int = 0
    status: InputDeviceStatus = field(
        default_factory=lambda: InputDeviceStatus(InputDeviceState.DISCONNECTED)
    )
    buttons: dict[str, bool] = field(default_factory=dict)
    axes: dict[str, float] = field(default_factory=dict)
    triggers: dict[str, float] = field(default_factory=dict)
    _button_timestamps: dict[str, int] = field(default_factory=dict, repr=False)
    _axis_timestamps: dict[str, int] = field(default_factory=dict, repr=False)
    _trigger_timestamps: dict[str, int] = field(default_factory=dict, repr=False)

    def __post_init__(self) -> None:
        _validate_non_negative_integer(self.debounce_ms, "Debounce interval")
        if (
            isinstance(self.deadzone, bool)
            or not isinstance(self.deadzone, (int, float))
            or not math.isfinite(self.deadzone)
            or not 0.0 <= self.deadzone < 1.0
        ):
            raise ValueError("Deadzone must be finite and between 0.0 and 1.0")
        _validate_non_negative_integer(
            self.min_axis_interval_ms, "Axis update interval"
        )
        _validate_non_negative_integer(
            self.min_trigger_interval_ms, "Trigger update interval"
        )
        if not isinstance(self.status, InputDeviceStatus):
            raise TypeError("Status must be an InputDeviceStatus")

    def set_status(self, status: InputDeviceStatus) -> None:
        if not isinstance(status, InputDeviceStatus):
            raise TypeError("Status must be an InputDeviceStatus")
        previous = self.status.state
        self.status = status
        if status.state in (
            InputDeviceState.DISCONNECTED,
            InputDeviceState.ERROR,
        ):
            self._clear_input()
        elif (
            status.state is InputDeviceState.READY
            and previous is not InputDeviceState.READY
        ):
            # A newly ready connection starts a fresh event-timing session.
            self._button_timestamps.clear()
            self._axis_timestamps.clear()
            self._trigger_timestamps.clear()

    def apply_button_event(self, event: ButtonEvent) -> bool:
        """Apply a debounced transition; return False when it is ignored."""
        if not isinstance(event, ButtonEvent):
            raise TypeError("Button event must be a ButtonEvent")
        self._require_ready()
        previous_time = self._button_timestamps.get(event.button_id)
        if previous_time is not None and event.timestamp_ms < previous_time:
            raise ValueError("Button event timestamp moved backwards")

        current = self.buttons.get(event.button_id, False)
        if event.pressed == current:
            return False
        if (
            previous_time is not None
            and event.timestamp_ms - previous_time < self.debounce_ms
        ):
            return False

        self.buttons[event.button_id] = event.pressed
        self._button_timestamps[event.button_id] = event.timestamp_ms
        return True

    def apply_axis_event(self, event: AxisEvent) -> bool:
        """Apply deadzone and optional rate limiting; return whether accepted."""
        if not isinstance(event, AxisEvent):
            raise TypeError("Axis event must be an AxisEvent")
        self._require_ready()
        previous_time = self._axis_timestamps.get(event.axis_id)
        if previous_time is not None and event.timestamp_ms < previous_time:
            raise ValueError("Axis event timestamp moved backwards")
        if (
            previous_time is not None
            and self.min_axis_interval_ms
            and event.timestamp_ms - previous_time < self.min_axis_interval_ms
        ):
            return False

        self.axes[event.axis_id] = self._apply_deadzone(event.value)
        self._axis_timestamps[event.axis_id] = event.timestamp_ms
        return True

    def apply_trigger_event(self, event: TriggerEvent) -> bool:
        """Store a normalized 0.0..1.0 trigger value with optional rate limit."""
        if not isinstance(event, TriggerEvent):
            raise TypeError("Trigger event must be a TriggerEvent")
        self._require_ready()
        previous_time = self._trigger_timestamps.get(event.trigger_id)
        if previous_time is not None and event.timestamp_ms < previous_time:
            raise ValueError("Trigger event timestamp moved backwards")
        if (
            previous_time is not None
            and self.min_trigger_interval_ms
            and event.timestamp_ms - previous_time < self.min_trigger_interval_ms
        ):
            return False

        self.triggers[event.trigger_id] = float(event.value)
        self._trigger_timestamps[event.trigger_id] = event.timestamp_ms
        return True

    def _apply_deadzone(self, value: float) -> float:
        magnitude = abs(value)
        if magnitude <= self.deadzone:
            return 0.0
        if self.deadzone == 0.0:
            return value
        scaled = (magnitude - self.deadzone) / (1.0 - self.deadzone)
        return math.copysign(scaled, value)

    def _clear_input(self) -> None:
        self.buttons.clear()
        self.axes.clear()
        self.triggers.clear()
        self._button_timestamps.clear()
        self._axis_timestamps.clear()
        self._trigger_timestamps.clear()

    def diagnostics(self) -> dict[str, object]:
        """Return a structured snapshot without inventing physical-device data."""
        return {
            "state": self.status.state.value,
            "error_code": self.status.error_code,
            "message": self.status.message,
            "buttons": dict(sorted(self.buttons.items())),
            "active_buttons": sorted(
                button_id for button_id, pressed in self.buttons.items() if pressed
            ),
            "axes": dict(sorted(self.axes.items())),
            "triggers": dict(sorted(self.triggers.items())),
            "filters": {
                "debounce_ms": self.debounce_ms,
                "deadzone": self.deadzone,
                "min_axis_interval_ms": self.min_axis_interval_ms,
                "min_trigger_interval_ms": self.min_trigger_interval_ms,
            },
        }

    def _require_ready(self) -> None:
        if self.status.state is not InputDeviceState.READY:
            raise RuntimeError(
                f"Input device is not ready: {self.status.state.value}"
            )
