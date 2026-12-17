"""Software model of normalized UI Board input events.

This module models event data and safe state handling only. It does not read
GPIO, USB HID, a microcontroller, or any physical input device.
"""

from dataclasses import dataclass, field
from enum import Enum
import math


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
        if not self.button_id.strip():
            raise ValueError("Button ID cannot be empty")
        if not isinstance(self.pressed, bool):
            raise TypeError("Button state must be boolean")
        if self.timestamp_ms < 0:
            raise ValueError("Event timestamp cannot be negative")


@dataclass(frozen=True)
class AxisEvent:
    axis_id: str
    value: float
    timestamp_ms: int

    def __post_init__(self) -> None:
        if not self.axis_id.strip():
            raise ValueError("Axis ID cannot be empty")
        if not math.isfinite(self.value) or not -1.0 <= self.value <= 1.0:
            raise ValueError("Axis value must be finite and between -1.0 and 1.0")
        if self.timestamp_ms < 0:
            raise ValueError("Event timestamp cannot be negative")


@dataclass(frozen=True)
class InputDeviceStatus:
    state: InputDeviceState
    error_code: str | None = None
    message: str | None = None

    def __post_init__(self) -> None:
        if self.state is InputDeviceState.ERROR and not (
            self.error_code and self.error_code.strip()
        ):
            raise ValueError("Error state requires an error code")


@dataclass
class InputState:
    """Tracks logical controls and clears stale input after device failure."""

    status: InputDeviceStatus = field(
        default_factory=lambda: InputDeviceStatus(InputDeviceState.DISCONNECTED)
    )
    buttons: dict[str, bool] = field(default_factory=dict)
    axes: dict[str, float] = field(default_factory=dict)

    def set_status(self, status: InputDeviceStatus) -> None:
        self.status = status
        if status.state in (
            InputDeviceState.DISCONNECTED,
            InputDeviceState.ERROR,
        ):
            self.buttons.clear()
            self.axes.clear()

    def apply_button_event(self, event: ButtonEvent) -> None:
        self._require_ready()
        self.buttons[event.button_id] = event.pressed

    def apply_axis_event(self, event: AxisEvent) -> None:
        self._require_ready()
        self.axes[event.axis_id] = event.value

    def _require_ready(self) -> None:
        if self.status.state is not InputDeviceState.READY:
            raise RuntimeError(
                f"Input device is not ready: {self.status.state.value}"
            )
