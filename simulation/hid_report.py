"""Logical USB HID gamepad report model.

This module builds report bytes and stores a draft HID descriptor. It does not
create a USB device, communicate with a controller, or validate against a
physical host.
"""

import math
from collections.abc import Sequence


# Generic Desktop / Game Pad, 16 buttons, 4-bit hat, 4 signed axes,
# and 2 unsigned triggers. Hat value 8 represents the null/neutral state.
HID_REPORT_DESCRIPTOR = bytes.fromhex(
    """
    05 01 09 05 A1 01
    05 09 19 01 29 10 15 00 25 01 95 10 75 01 81 02
    05 01 09 39 15 00 25 07 75 04 95 01 81 42
    75 04 95 01 81 03
    09 30 09 31 09 33 09 34
    16 00 80 26 FF 7F 75 10 95 04 81 02
    09 32 09 35 15 00 26 FF 00 75 08 95 02 81 02
    C0
    """
)

REPORT_SIZE_BYTES = 13
HAT_NEUTRAL = 8


def normalized_axis_to_int16(value: float) -> int:
    """Convert a normalized -1.0..1.0 axis value to signed HID range."""
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise TypeError("Axis value must be a number")
    if not math.isfinite(value) or not -1.0 <= value <= 1.0:
        raise ValueError("Axis value must be finite and between -1.0 and 1.0")
    if value == -1.0:
        return -32768
    return round(value * 32767)


def normalized_trigger_to_uint8(value: float) -> int:
    """Convert a normalized 0.0..1.0 trigger value to unsigned 8-bit."""
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise TypeError("Trigger value must be a number")
    if not math.isfinite(value) or not 0.0 <= value <= 1.0:
        raise ValueError("Trigger value must be finite and between 0.0 and 1.0")
    return round(value * 255)


def pack_gamepad_report(
    buttons: int,
    hat: int,
    axes: Sequence[int],
    triggers: Sequence[int],
) -> bytes:
    """Pack one 13-byte report in the documented little-endian field order."""
    _require_integer("Buttons", buttons)
    _require_integer("Hat", hat)
    if not 0 <= buttons <= 0xFFFF:
        raise ValueError("Buttons must fit in 16 bits")
    if not 0 <= hat <= HAT_NEUTRAL:
        raise ValueError("Hat must be between 0 and 8")

    if not isinstance(axes, Sequence) or isinstance(axes, (str, bytes)):
        raise TypeError("Axes must be a sequence of integers")
    if not isinstance(triggers, Sequence) or isinstance(triggers, (str, bytes)):
        raise TypeError("Triggers must be a sequence of integers")
    if len(axes) != 4:
        raise ValueError("Exactly four axes are required")
    if len(triggers) != 2:
        raise ValueError("Exactly two triggers are required")

    report = bytearray()
    report.extend(buttons.to_bytes(2, "little"))
    report.append(hat)  # low nibble = hat; high nibble = constant padding

    for axis in axes:
        _require_integer("Axis", axis)
        if not -32768 <= axis <= 32767:
            raise ValueError("Axis values must fit in signed 16 bits")
        report.extend(axis.to_bytes(2, "little", signed=True))

    for trigger in triggers:
        _require_integer("Trigger", trigger)
        if not 0 <= trigger <= 255:
            raise ValueError("Trigger values must fit in unsigned 8 bits")
        report.append(trigger)

    if len(report) != REPORT_SIZE_BYTES:
        raise RuntimeError("Internal HID report size mismatch")
    return bytes(report)


def _require_integer(name: str, value: int) -> None:
    if isinstance(value, bool) or not isinstance(value, int):
        raise TypeError(f"{name} value must be an integer")
