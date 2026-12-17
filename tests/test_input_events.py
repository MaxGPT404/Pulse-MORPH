import unittest

from simulation.input_events import (
    AxisEvent,
    ButtonEvent,
    InputDeviceState,
    InputDeviceStatus,
    InputState,
)


class InputEventsTests(unittest.TestCase):
    def setUp(self):
        self.input = InputState()
        self.input.set_status(InputDeviceStatus(InputDeviceState.READY))

    def test_button_press_and_release_are_tracked(self):
        self.input.apply_button_event(ButtonEvent("A", True, 100))
        self.assertTrue(self.input.buttons["A"])

        self.input.apply_button_event(ButtonEvent("A", False, 120))
        self.assertFalse(self.input.buttons["A"])

    def test_axis_value_is_tracked(self):
        self.input.apply_axis_event(AxisEvent("left_x", -0.75, 100))
        self.assertEqual(self.input.axes["left_x"], -0.75)

    def test_axis_accepts_boundary_values(self):
        self.input.apply_axis_event(AxisEvent("left_y", -1.0, 100))
        self.input.apply_axis_event(AxisEvent("right_y", 1.0, 110))
        self.assertEqual(self.input.axes["left_y"], -1.0)
        self.assertEqual(self.input.axes["right_y"], 1.0)

    def test_empty_button_id_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "Button ID cannot be empty"):
            ButtonEvent(" ", True, 0)

    def test_non_boolean_button_state_is_rejected(self):
        with self.assertRaisesRegex(TypeError, "must be boolean"):
            ButtonEvent("A", 1, 0)

    def test_negative_button_timestamp_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "cannot be negative"):
            ButtonEvent("A", True, -1)

    def test_empty_axis_id_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "Axis ID cannot be empty"):
            AxisEvent("", 0.0, 0)

    def test_axis_outside_normalized_range_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "between -1.0 and 1.0"):
            AxisEvent("left_x", 1.1, 0)

    def test_non_finite_axis_value_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "finite"):
            AxisEvent("left_x", float("nan"), 0)


    def test_connected_device_is_not_ready_for_events(self):
        input_state = InputState()
        input_state.set_status(InputDeviceStatus(InputDeviceState.CONNECTED))
        with self.assertRaisesRegex(RuntimeError, "not ready: connected"):
            input_state.apply_axis_event(AxisEvent("left_x", 0.0, 0))

    def test_error_status_requires_error_code(self):
        with self.assertRaisesRegex(ValueError, "requires an error code"):
            InputDeviceStatus(InputDeviceState.ERROR)

    def test_events_are_rejected_until_device_is_ready(self):
        input_state = InputState()
        with self.assertRaisesRegex(RuntimeError, "not ready: disconnected"):
            input_state.apply_button_event(ButtonEvent("A", True, 0))

    def test_disconnect_clears_held_buttons_and_axes(self):
        self.input.apply_button_event(ButtonEvent("A", True, 10))
        self.input.apply_axis_event(AxisEvent("left_x", 0.8, 11))

        self.input.set_status(InputDeviceStatus(InputDeviceState.DISCONNECTED))

        self.assertEqual(self.input.buttons, {})
        self.assertEqual(self.input.axes, {})

    def test_error_clears_stale_input_and_preserves_error(self):
        self.input.apply_button_event(ButtonEvent("B", True, 10))
        error = InputDeviceStatus(
            InputDeviceState.ERROR, error_code="USB_LOST", message="Connection lost"
        )

        self.input.set_status(error)

        self.assertEqual(self.input.buttons, {})
        self.assertEqual(self.input.status.error_code, "USB_LOST")
        with self.assertRaisesRegex(RuntimeError, "not ready: error"):
            self.input.apply_button_event(ButtonEvent("B", False, 20))


if __name__ == "__main__":
    unittest.main()
