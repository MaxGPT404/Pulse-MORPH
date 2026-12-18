import unittest

from simulation.input_events import (
    AxisEvent,
    ButtonEvent,
    InputDeviceState,
    InputDeviceStatus,
    InputState,
    TriggerEvent,
)
from simulation.hid_report import (
    build_gamepad_report,
    HID_REPORT_DESCRIPTOR,
    HAT_NEUTRAL,
    REPORT_SIZE_BYTES,
    normalized_axis_to_int16,
    normalized_trigger_to_uint8,
    pack_gamepad_report,
)


class HidReportTests(unittest.TestCase):
    def test_logical_input_state_maps_to_hid_report(self):
        state = InputState(deadzone=0.0)
        state.set_status(InputDeviceStatus(InputDeviceState.READY))
        state.apply_button_event(ButtonEvent("A", True, 100))
        state.apply_button_event(ButtonEvent("B", True, 100))
        state.apply_axis_event(AxisEvent("lx", -1.0, 100))
        state.apply_axis_event(AxisEvent("ly", 0.5, 100))
        state.apply_axis_event(AxisEvent("rx", 0.0, 100))
        state.apply_axis_event(AxisEvent("ry", 1.0, 100))
        state.apply_trigger_event(TriggerEvent("lt", 0.25, 100))
        state.apply_trigger_event(TriggerEvent("rt", 1.0, 100))

        report = build_gamepad_report(
            state, {"A": 0, "B": 1}, ("lx", "ly", "rx", "ry"), ("lt", "rt")
        )
        expected = pack_gamepad_report(
            0b11, HAT_NEUTRAL,
            (-32768, 16384, 0, 32767),
            (64, 255),
        )
        self.assertEqual(report, expected)

    def test_logical_input_defaults_missing_axes_and_triggers_to_neutral(self):
        state = InputState()
        state.set_status(InputDeviceStatus(InputDeviceState.READY))
        report = build_gamepad_report(
            state, {}, ("lx", "ly", "rx", "ry"), ("lt", "rt")
        )
        self.assertEqual(
            report,
            pack_gamepad_report(0, HAT_NEUTRAL, (0, 0, 0, 0), (0, 0)),
        )

    def test_reconnect_report_does_not_replay_stale_controls(self):
        state = InputState(deadzone=0.0)
        state.set_status(InputDeviceStatus(InputDeviceState.READY))
        state.apply_button_event(ButtonEvent("A", True, 100))
        state.apply_axis_event(AxisEvent("lx", 0.9, 100))
        state.apply_trigger_event(TriggerEvent("lt", 1.0, 100))

        state.set_status(InputDeviceStatus(InputDeviceState.DISCONNECTED))
        with self.assertRaisesRegex(RuntimeError, "must be READY"):
            build_gamepad_report(
                state, {"A": 0}, ("lx", "ly", "rx", "ry"), ("lt", "rt")
            )

        state.set_status(InputDeviceStatus(InputDeviceState.CONNECTED))
        state.set_status(InputDeviceStatus(InputDeviceState.READY))
        report = build_gamepad_report(
            state, {"A": 0}, ("lx", "ly", "rx", "ry"), ("lt", "rt")
        )
        self.assertEqual(
            report,
            pack_gamepad_report(0, HAT_NEUTRAL, (0, 0, 0, 0), (0, 0)),
        )

    def test_logical_input_rejects_unmapped_axes_and_triggers(self):
        state = InputState(deadzone=0.0)
        state.set_status(InputDeviceStatus(InputDeviceState.READY))
        state.apply_axis_event(AxisEvent("extra_axis", 0.5, 100))
        with self.assertRaisesRegex(ValueError, "Unmapped axis IDs"):
            build_gamepad_report(
                state, {}, ("lx", "ly", "rx", "ry"), ("lt", "rt")
            )

        state.axes.clear()
        state.apply_trigger_event(TriggerEvent("extra_trigger", 0.5, 100))
        with self.assertRaisesRegex(ValueError, "Unmapped trigger IDs"):
            build_gamepad_report(
                state, {}, ("lx", "ly", "rx", "ry"), ("lt", "rt")
            )

    def test_logical_input_rejects_mutated_non_boolean_button_state(self):
        state = InputState()
        state.set_status(InputDeviceStatus(InputDeviceState.READY))
        state.buttons["A"] = 1
        with self.assertRaisesRegex(TypeError, "must be boolean"):
            build_gamepad_report(
                state, {"A": 0}, ("lx", "ly", "rx", "ry"), ("lt", "rt")
            )

    def test_logical_input_requires_ready_device(self):
        with self.assertRaisesRegex(RuntimeError, "must be READY"):
            build_gamepad_report(
                InputState(), {}, ("lx", "ly", "rx", "ry"), ("lt", "rt")
            )

    def test_logical_input_rejects_unmapped_buttons(self):
        state = InputState()
        state.set_status(InputDeviceStatus(InputDeviceState.READY))
        state.apply_button_event(ButtonEvent("UNKNOWN", True, 100))
        with self.assertRaisesRegex(ValueError, "Unmapped button IDs"):
            build_gamepad_report(
                state, {}, ("lx", "ly", "rx", "ry"), ("lt", "rt")
            )

    def test_logical_input_rejects_duplicate_or_invalid_button_bits(self):
        state = InputState()
        state.set_status(InputDeviceStatus(InputDeviceState.READY))
        for mapping in ({"A": 0, "B": 0}, {"A": 16}, {"A": True}):
            with self.subTest(mapping=mapping):
                with self.assertRaises((ValueError, TypeError)):
                    build_gamepad_report(
                        state, mapping, ("lx", "ly", "rx", "ry"), ("lt", "rt")
                    )

    def test_logical_input_rejects_invalid_axis_and_trigger_mappings(self):
        state = InputState()
        state.set_status(InputDeviceStatus(InputDeviceState.READY))
        with self.assertRaisesRegex(ValueError, "four axis IDs"):
            build_gamepad_report(state, {}, ("lx", "ly"), ("lt", "rt"))
        with self.assertRaisesRegex(ValueError, "two trigger IDs"):
            build_gamepad_report(state, {}, ("lx", "ly", "rx", "ry"), ("lt",))
        with self.assertRaisesRegex(ValueError, "unique"):
            build_gamepad_report(
                state, {}, ("lx", "ly", "rx", "lx"), ("lt", "rt")
            )

    def test_descriptor_is_present_and_non_empty(self):
        self.assertIsInstance(HID_REPORT_DESCRIPTOR, bytes)
        self.assertGreater(len(HID_REPORT_DESCRIPTOR), 0)
        self.assertEqual(HID_REPORT_DESCRIPTOR[-1], 0xC0)

    def test_report_has_expected_size_and_field_order(self):
        report = pack_gamepad_report(
            buttons=0x1234,
            hat=2,
            axes=(1, -2, 0x1234, -0x1234),
            triggers=(0x56, 0x78),
        )
        self.assertEqual(len(report), REPORT_SIZE_BYTES)
        self.assertEqual(
            report,
            bytes.fromhex("34 12 02 01 00 FE FF 34 12 CC ED 56 78"),
        )

    def test_all_buttons_can_be_set(self):
        report = pack_gamepad_report(0xFFFF, HAT_NEUTRAL, (0, 0, 0, 0), (0, 0))
        self.assertEqual(report[:2], b"\xff\xff")

    def test_hat_neutral_is_encoded_as_eight(self):
        report = pack_gamepad_report(0, HAT_NEUTRAL, (0, 0, 0, 0), (0, 0))
        self.assertEqual(report[2], 8)

    def test_hat_rejects_values_outside_range(self):
        for value in (-1, 9):
            with self.subTest(value=value):
                with self.assertRaisesRegex(ValueError, "between 0 and 8"):
                    pack_gamepad_report(0, value, (0, 0, 0, 0), (0, 0))

    def test_reserved_hat_nibble_is_zero(self):
        report = pack_gamepad_report(0, 7, (0, 0, 0, 0), (0, 0))
        self.assertEqual(report[2] & 0xF0, 0)

    def test_axis_signed_boundaries_round_trip(self):
        report = pack_gamepad_report(
            0, 8, (-32768, 32767, -1, 0), (0, 255)
        )
        values = tuple(
            int.from_bytes(report[offset:offset + 2], "little", signed=True)
            for offset in (3, 5, 7, 9)
        )
        self.assertEqual(values, (-32768, 32767, -1, 0))

    def test_trigger_boundaries(self):
        report = pack_gamepad_report(0, 8, (0, 0, 0, 0), (0, 255))
        self.assertEqual(report[-2:], bytes((0, 255)))

    def test_wrong_number_of_axes_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "four axes"):
            pack_gamepad_report(0, 8, (0, 0, 0), (0, 0))

    def test_wrong_number_of_triggers_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "two triggers"):
            pack_gamepad_report(0, 8, (0, 0, 0, 0), (0,))

    def test_non_sequence_axes_and_triggers_are_rejected(self):
        with self.assertRaisesRegex(TypeError, "Axes must be a sequence"):
            pack_gamepad_report(0, 8, None, (0, 0))
        with self.assertRaisesRegex(TypeError, "Triggers must be a sequence"):
            pack_gamepad_report(0, 8, (0, 0, 0, 0), "00")

    def test_boolean_hat_is_rejected(self):
        with self.assertRaisesRegex(TypeError, "Hat value"):
            pack_gamepad_report(0, True, (0, 0, 0, 0), (0, 0))

    def test_boolean_axis_and_trigger_values_are_rejected(self):
        with self.assertRaisesRegex(TypeError, "Axis value"):
            pack_gamepad_report(0, 8, (True, 0, 0, 0), (0, 0))
        with self.assertRaisesRegex(TypeError, "Trigger value"):
            pack_gamepad_report(0, 8, (0, 0, 0, 0), (False, 0))

    def test_normalized_converters_reject_non_numeric_values(self):
        with self.assertRaisesRegex(TypeError, "Axis value"):
            normalized_axis_to_int16("0.5")
        with self.assertRaisesRegex(TypeError, "Trigger value"):
            normalized_trigger_to_uint8("0.5")
        with self.assertRaisesRegex(TypeError, "Axis value"):
            normalized_axis_to_int16(True)
        with self.assertRaisesRegex(TypeError, "Trigger value"):
            normalized_trigger_to_uint8(False)

    def test_button_range_is_checked(self):
        for value in (-1, 0x10000):
            with self.subTest(value=value):
                with self.assertRaisesRegex(ValueError, "fit in 16 bits"):
                    pack_gamepad_report(value, 8, (0, 0, 0, 0), (0, 0))

    def test_axis_range_is_checked(self):
        for value in (-32769, 32768):
            with self.subTest(value=value):
                with self.assertRaisesRegex(ValueError, "signed 16 bits"):
                    pack_gamepad_report(0, 8, (value, 0, 0, 0), (0, 0))

    def test_trigger_range_is_checked(self):
        for value in (-1, 256):
            with self.subTest(value=value):
                with self.assertRaisesRegex(ValueError, "unsigned 8 bits"):
                    pack_gamepad_report(0, 8, (0, 0, 0, 0), (value, 0))

    def test_boolean_is_not_accepted_as_integer_field(self):
        with self.assertRaisesRegex(TypeError, "Buttons value"):
            pack_gamepad_report(True, 8, (0, 0, 0, 0), (0, 0))

    def test_normalized_axis_conversion_boundaries(self):
        self.assertEqual(normalized_axis_to_int16(-1.0), -32768)
        self.assertEqual(normalized_axis_to_int16(0.0), 0)
        self.assertEqual(normalized_axis_to_int16(1.0), 32767)

    def test_normalized_axis_conversion_rejects_invalid_values(self):
        for value in (-1.1, 1.1, float("nan"), float("inf")):
            with self.subTest(value=value):
                with self.assertRaises(ValueError):
                    normalized_axis_to_int16(value)

    def test_normalized_trigger_conversion_boundaries(self):
        self.assertEqual(normalized_trigger_to_uint8(0.0), 0)
        self.assertEqual(normalized_trigger_to_uint8(1.0), 255)

    def test_normalized_trigger_conversion_rejects_invalid_values(self):
        for value in (-0.1, 1.1, float("nan"), float("inf")):
            with self.subTest(value=value):
                with self.assertRaises(ValueError):
                    normalized_trigger_to_uint8(value)


if __name__ == "__main__":
    unittest.main()
