import unittest

from simulation.input_events import (
    AxisEvent,
    ButtonEvent,
    InputDeviceState,
    InputDeviceStatus,
    InputState,
    TriggerEvent,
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
        self.assertAlmostEqual(self.input.axes["left_x"], -0.7282608695652174)

    def test_axis_accepts_boundary_values(self):
        self.input.apply_axis_event(AxisEvent("left_y", -1.0, 100))
        self.input.apply_axis_event(AxisEvent("right_y", 1.0, 110))
        self.assertEqual(self.input.axes["left_y"], -1.0)
        self.assertEqual(self.input.axes["right_y"], 1.0)

    def test_empty_button_id_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "Button ID cannot be empty"):
            ButtonEvent(" ", True, 0)

    def test_non_string_button_id_is_rejected(self):
        with self.assertRaisesRegex(TypeError, "Button ID must be a string"):
            ButtonEvent(None, True, 0)

    def test_non_boolean_button_state_is_rejected(self):
        with self.assertRaisesRegex(TypeError, "must be boolean"):
            ButtonEvent("A", 1, 0)

    def test_button_timestamp_must_be_non_negative_integer(self):
        for timestamp in (-1, 1.5, True):
            with self.subTest(timestamp=timestamp):
                with self.assertRaises((TypeError, ValueError)):
                    ButtonEvent("A", True, timestamp)

    def test_empty_axis_id_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "Axis ID cannot be empty"):
            AxisEvent("", 0.0, 0)

    def test_non_string_axis_id_is_rejected(self):
        with self.assertRaisesRegex(TypeError, "Axis ID must be a string"):
            AxisEvent(None, 0.0, 0)

    def test_axis_outside_normalized_range_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "between -1.0 and 1.0"):
            AxisEvent("left_x", 1.1, 0)

    def test_non_finite_axis_value_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "finite"):
            AxisEvent("left_x", float("nan"), 0)

    def test_non_numeric_axis_value_is_rejected(self):
        with self.assertRaisesRegex(TypeError, "must be numeric"):
            AxisEvent("left_x", "0.5", 0)

    def test_axis_timestamp_must_be_non_negative_integer(self):
        for timestamp in (-1, 1.5, True):
            with self.subTest(timestamp=timestamp):
                with self.assertRaises((TypeError, ValueError)):
                    AxisEvent("left_x", 0.5, timestamp)

    def test_button_debounce_ignores_fast_release(self):
        self.assertTrue(self.input.apply_button_event(ButtonEvent("A", True, 100)))
        self.assertFalse(self.input.apply_button_event(ButtonEvent("A", False, 110)))
        self.assertTrue(self.input.buttons["A"])
        self.assertTrue(self.input.apply_button_event(ButtonEvent("A", False, 120)))
        self.assertFalse(self.input.buttons["A"])

    def test_repeated_button_state_is_ignored(self):
        self.assertTrue(self.input.apply_button_event(ButtonEvent("A", True, 100)))
        self.assertFalse(self.input.apply_button_event(ButtonEvent("A", True, 150)))

    def test_button_timestamp_must_not_move_backwards(self):
        self.input.apply_button_event(ButtonEvent("A", True, 100))
        with self.assertRaisesRegex(ValueError, "moved backwards"):
            self.input.apply_button_event(ButtonEvent("A", False, 90))

    def test_axis_deadzone_suppresses_small_values(self):
        self.input.apply_axis_event(AxisEvent("left_x", 0.05, 100))
        self.assertEqual(self.input.axes["left_x"], 0.0)

    def test_axis_deadzone_rescales_values_outside_deadzone(self):
        self.input.apply_axis_event(AxisEvent("left_x", 0.54, 100))
        self.assertAlmostEqual(self.input.axes["left_x"], 0.5)
        self.input.apply_axis_event(AxisEvent("left_y", -0.54, 110))
        self.assertAlmostEqual(self.input.axes["left_y"], -0.5)

    def test_axis_rate_limit_can_reject_fast_updates(self):
        input_state = InputState(min_axis_interval_ms=8)
        input_state.set_status(InputDeviceStatus(InputDeviceState.READY))
        self.assertTrue(input_state.apply_axis_event(AxisEvent("left_x", 0.2, 100)))
        self.assertFalse(input_state.apply_axis_event(AxisEvent("left_x", 0.4, 105)))
        self.assertAlmostEqual(input_state.axes["left_x"], 0.13043478260869565)
        self.assertTrue(input_state.apply_axis_event(AxisEvent("left_x", 0.6, 108)))

    def test_axis_timestamp_must_not_move_backwards(self):
        self.input.apply_axis_event(AxisEvent("left_x", 0.2, 100))
        with self.assertRaisesRegex(ValueError, "moved backwards"):
            self.input.apply_axis_event(AxisEvent("left_x", 0.3, 99))

    def test_invalid_filter_settings_are_rejected(self):
        with self.assertRaisesRegex(ValueError, "Debounce interval"):
            InputState(debounce_ms=-1)
        with self.assertRaisesRegex(ValueError, "Deadzone"):
            InputState(deadzone=1.0)
        with self.assertRaisesRegex(ValueError, "Axis update interval"):
            InputState(min_axis_interval_ms=-1)

    def test_filter_settings_reject_wrong_types(self):
        for kwargs in (
            {"debounce_ms": 2.5},
            {"debounce_ms": True},
            {"deadzone": True},
            {"deadzone": "0.1"},
            {"min_axis_interval_ms": 3.5},
        ):
            with self.subTest(kwargs=kwargs):
                with self.assertRaises((TypeError, ValueError)):
                    InputState(**kwargs)

    def test_reconnect_starts_a_fresh_input_session(self):
        self.input.apply_button_event(ButtonEvent("A", True, 100))
        self.input.set_status(InputDeviceStatus(InputDeviceState.DISCONNECTED))
        self.input.set_status(InputDeviceStatus(InputDeviceState.CONNECTED))
        self.input.set_status(InputDeviceStatus(InputDeviceState.READY))
        self.assertTrue(self.input.apply_button_event(ButtonEvent("A", True, 0)))
        self.assertTrue(self.input.buttons["A"])

    def test_error_clears_filter_history(self):
        self.input.apply_button_event(ButtonEvent("A", True, 100))
        self.input.set_status(InputDeviceStatus(InputDeviceState.ERROR, error_code="LINK_LOST"))
        self.input.set_status(InputDeviceStatus(InputDeviceState.READY))
        self.assertTrue(self.input.apply_button_event(ButtonEvent("A", True, 0)))

    def test_transition_from_ready_to_connected_clears_stale_input(self):
        self.input.apply_button_event(ButtonEvent("A", True, 100))
        self.input.apply_axis_event(AxisEvent("left_x", 0.7, 101))
        self.input.apply_trigger_event(TriggerEvent("left", 0.8, 102))

        self.input.set_status(InputDeviceStatus(InputDeviceState.CONNECTED))

        self.assertEqual(self.input.buttons, {})
        self.assertEqual(self.input.axes, {})
        self.assertEqual(self.input.triggers, {})
        self.assertEqual(self.input.diagnostics()["state"], "connected")

    def test_connected_to_ready_starts_with_clean_input_state(self):
        self.input.apply_button_event(ButtonEvent("A", True, 100))
        self.input.set_status(InputDeviceStatus(InputDeviceState.CONNECTED))
        self.input.set_status(InputDeviceStatus(InputDeviceState.READY))

        self.assertEqual(self.input.buttons, {})
        self.assertTrue(self.input.apply_button_event(ButtonEvent("A", True, 0)))

    def test_connected_device_is_not_ready_for_events(self):
        input_state = InputState()
        input_state.set_status(InputDeviceStatus(InputDeviceState.CONNECTED))
        with self.assertRaisesRegex(RuntimeError, "not ready: connected"):
            input_state.apply_axis_event(AxisEvent("left_x", 0.0, 0))

    def test_error_status_requires_error_code(self):
        with self.assertRaisesRegex(ValueError, "requires an error code"):
            InputDeviceStatus(InputDeviceState.ERROR)

    def test_status_rejects_invalid_state_type(self):
        with self.assertRaisesRegex(TypeError, "InputDeviceState"):
            InputDeviceStatus("ready")

    def test_status_rejects_invalid_error_code_and_message(self):
        with self.assertRaisesRegex(TypeError, "Error code"):
            InputDeviceStatus(InputDeviceState.ERROR, error_code=123)
        with self.assertRaisesRegex(TypeError, "Status message"):
            InputDeviceStatus(InputDeviceState.READY, message=123)

    def test_input_state_rejects_invalid_status(self):
        with self.assertRaisesRegex(TypeError, "InputDeviceStatus"):
            InputState(status=None)
        with self.assertRaisesRegex(TypeError, "InputDeviceStatus"):
            self.input.set_status("ready")

    def test_event_handlers_reject_wrong_event_types(self):
        with self.assertRaisesRegex(TypeError, "ButtonEvent"):
            self.input.apply_button_event("A")
        with self.assertRaisesRegex(TypeError, "AxisEvent"):
            self.input.apply_axis_event({"axis": "left_x"})

    def test_trigger_values_are_tracked_in_normalized_range(self):
        self.assertTrue(self.input.apply_trigger_event(TriggerEvent("left", 0.0, 100)))
        self.assertTrue(self.input.apply_trigger_event(TriggerEvent("right", 1.0, 110)))
        self.assertEqual(self.input.triggers, {"left": 0.0, "right": 1.0})

    def test_trigger_rejects_invalid_id_and_values(self):
        with self.assertRaisesRegex(ValueError, "Trigger ID cannot be empty"):
            TriggerEvent(" ", 0.5, 0)
        with self.assertRaisesRegex(TypeError, "Trigger ID must be a string"):
            TriggerEvent(None, 0.5, 0)
        with self.assertRaisesRegex(ValueError, "between 0.0 and 1.0"):
            TriggerEvent("left", 1.1, 0)
        with self.assertRaisesRegex(TypeError, "must be numeric"):
            TriggerEvent("left", "0.5", 0)

    def test_trigger_timestamp_and_rate_limit_are_checked(self):
        input_state = InputState(min_trigger_interval_ms=10)
        input_state.set_status(InputDeviceStatus(InputDeviceState.READY))
        self.assertTrue(input_state.apply_trigger_event(TriggerEvent("left", 0.2, 100)))
        self.assertFalse(input_state.apply_trigger_event(TriggerEvent("left", 0.8, 105)))
        self.assertEqual(input_state.triggers["left"], 0.2)
        self.assertTrue(input_state.apply_trigger_event(TriggerEvent("left", 0.8, 110)))
        with self.assertRaisesRegex(ValueError, "moved backwards"):
            input_state.apply_trigger_event(TriggerEvent("left", 0.4, 109))

    def test_trigger_events_require_ready_and_correct_type(self):
        input_state = InputState()
        with self.assertRaisesRegex(RuntimeError, "not ready"):
            input_state.apply_trigger_event(TriggerEvent("left", 0.5, 0))
        with self.assertRaisesRegex(TypeError, "TriggerEvent"):
            self.input.apply_trigger_event("left")

    def test_trigger_timestamp_must_be_non_negative_integer(self):
        for timestamp in (-1, 1.5, True):
            with self.subTest(timestamp=timestamp):
                with self.assertRaises((TypeError, ValueError)):
                    TriggerEvent("left", 0.5, timestamp)

    def test_trigger_interval_must_be_non_negative_integer(self):
        for value in (-1, 1.5, True):
            with self.subTest(value=value):
                with self.assertRaises((TypeError, ValueError)):
                    InputState(min_trigger_interval_ms=value)

    def test_diagnostics_report_input_state_and_filters(self):
        self.input.apply_button_event(ButtonEvent("A", True, 10))
        self.input.apply_button_event(ButtonEvent("B", False, 11))
        self.input.apply_axis_event(AxisEvent("left_x", 0.8, 12))
        self.input.apply_trigger_event(TriggerEvent("left", 0.6, 13))
        report = self.input.diagnostics()

        self.assertEqual(report["state"], "ready")
        self.assertEqual(report["active_buttons"], ["A"])
        self.assertEqual(report["buttons"], {"A": True})
        self.assertAlmostEqual(report["axes"]["left_x"], 0.782608695652174)
        self.assertEqual(report["triggers"], {"left": 0.6})
        self.assertEqual(report["filters"]["debounce_ms"], 20)
        self.assertEqual(report["error_code"], None)

    def test_diagnostics_preserve_error_and_clear_stale_controls(self):
        self.input.apply_button_event(ButtonEvent("A", True, 10))
        self.input.apply_axis_event(AxisEvent("left_x", 0.8, 11))
        self.input.apply_trigger_event(TriggerEvent("left", 0.7, 12))
        self.input.set_status(InputDeviceStatus(
            InputDeviceState.ERROR, error_code="LINK_LOST", message="Link lost"
        ))
        report = self.input.diagnostics()

        self.assertEqual(report["state"], "error")
        self.assertEqual(report["error_code"], "LINK_LOST")
        self.assertEqual(report["message"], "Link lost")
        self.assertEqual(report["active_buttons"], [])
        self.assertEqual(report["axes"], {})
        self.assertEqual(report["triggers"], {})

    def test_disconnect_clears_held_buttons_axes_and_triggers(self):
        self.input.apply_button_event(ButtonEvent("A", True, 10))
        self.input.apply_axis_event(AxisEvent("left_x", 0.8, 11))
        self.input.apply_trigger_event(TriggerEvent("left", 0.7, 12))
        self.input.set_status(InputDeviceStatus(InputDeviceState.DISCONNECTED))
        self.assertEqual(self.input.buttons, {})
        self.assertEqual(self.input.axes, {})
        self.assertEqual(self.input.triggers, {})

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
