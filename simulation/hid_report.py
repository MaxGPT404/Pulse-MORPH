"""Logical USB HID gamepad report model.

This module builds report bytes and stores a draft HID descriptor. It does not
create a USB device, communicate with a controller, or validate against a
physical host.
"""

import math
from collections.abc import Mapping, Sequence

from simulation.input_events import InputDeviceState, InputState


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



def build_gamepad_report(
    input_state: InputState,
    button_bits: Mapping[str, int],
    axis_ids: Sequence[str],
    trigger_ids: Sequence[str],
    hat_value: int = HAT_NEUTRAL,
) -> bytes:
    """Convert a READY logical input state into the draft 13-byte HID report.

    Physical control names and their bit positions are deliberately supplied
    by the caller; this function does not invent the final MORPH button layout.
    Missing configured axes/triggers are encoded as neutral (0). Any observed
    button absent from button_bits is rejected instead of silently discarded.
    """
    if not isinstance(input_state, InputState):
        raise TypeError("Input state must be an InputState")
    if not hasattr(input_state, "status") or not hasattr(input_state.status, "state"):
        raise TypeError("Input state has an invalid device status")
    if input_state.status.state is not InputDeviceState.READY:
        raise RuntimeError("Input device must be READY to build a gamepad report")
    if not isinstance(button_bits, Mapping):
        raise TypeError("Button mapping must be a mapping")
    if not isinstance(axis_ids, Sequence) or isinstance(axis_ids, (str, bytes)):
        raise TypeError("Axis IDs must be a sequence")
    if not isinstance(trigger_ids, Sequence) or isinstance(trigger_ids, (str, bytes)):
        raise TypeError("Trigger IDs must be a sequence")
    if len(axis_ids) != 4:
        raise ValueError("Exactly four axis IDs are required")
    if len(trigger_ids) != 2:
        raise ValueError("Exactly two trigger IDs are required")

    seen_bits = set()
    for button_id, bit in button_bits.items():
        if not isinstance(button_id, str) or not button_id.strip():
            raise ValueError("Button mapping IDs must be non-empty strings")
        _require_integer("Button bit", bit)
        if not 0 <= bit < 16:
            raise ValueError("Button bit positions must be between 0 and 15")
        if bit in seen_bits:
            raise ValueError("Button bit positions must be unique")
        seen_bits.add(bit)

    for button_id, pressed in input_state.buttons.items():
        if not isinstance(button_id, str) or not button_id.strip():
            raise ValueError("Input button IDs must be non-empty strings")
        if not isinstance(pressed, bool):
            raise TypeError("Input button states must be boolean")

    if set(input_state.buttons) - set(button_bits):
        missing = sorted(set(input_state.buttons) - set(button_bits))
        raise ValueError(f"Unmapped button IDs: {', '.join(missing)}")

    for label, identifiers, expected in (
        ("Axis", axis_ids, 4),
        ("Trigger", trigger_ids, 2),
    ):
        if any(not isinstance(item, str) or not item.strip() for item in identifiers):
            raise ValueError(f"{label} IDs must be non-empty strings")
        if len(set(identifiers)) != expected:
            raise ValueError(f"{label} IDs must be unique")

    unknown_axes = set(input_state.axes) - set(axis_ids)
    if unknown_axes:
        raise ValueError(f"Unmapped axis IDs: {', '.join(sorted(unknown_axes))}")
    unknown_triggers = set(input_state.triggers) - set(trigger_ids)
    if unknown_triggers:
        raise ValueError(
            f"Unmapped trigger IDs: {', '.join(sorted(unknown_triggers))}"
        )

    buttons = 0
    for button_id, bit in button_bits.items():
        if input_state.buttons.get(button_id, False):
            buttons |= 1 << bit

    axes = tuple(
        normalized_axis_to_int16(input_state.axes.get(axis_id, 0.0))
        for axis_id in axis_ids
    )
    triggers = tuple(
        normalized_trigger_to_uint8(input_state.triggers.get(trigger_id, 0.0))
        for trigger_id in trigger_ids
    )
    return pack_gamepad_report(buttons, hat_value, axes, triggers)
