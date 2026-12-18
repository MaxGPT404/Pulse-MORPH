import unittest

from simulation.input_events import (
    AxisEvent,
    ButtonEvent,
    InputDeviceState,
    InputDeviceStatus,
    InputState,
    TriggerEvent,
)
from simulation.input_mapping import (
    AxisBinding,
    ButtonBinding,
    InputMappingProfile,
    TriggerBinding,
)
from simulation.ui_modes import UIMode


class InputMappingTests(unittest.TestCase):
    def setUp(self):
        self.input = InputState()
        self.input.set_status(InputDeviceStatus(InputDeviceState.READY))
        self.profile = InputMappingProfile(
            "default-layout",
            "Default MORPH control layout",
            button_bindings=(
                ButtonBinding(UIMode.CONSOLE_GAME, "A", "ui.confirm"),
                ButtonBinding(UIMode.CONSOLE_GAME, "START", "ui.menu"),
                ButtonBinding(UIMode.COMPUTER, "A", "ui.enter"),
                ButtonBinding(UIMode.COMPUTER, "START", "ui.system_menu"),
                ButtonBinding(UIMode.COMPUTER, "B", "ui.enter"),
            ),
            axis_bindings=(
                AxisBinding(UIMode.CONSOLE_GAME, "left_x", "game.move_x"),
                AxisBinding(UIMode.COMPUTER, "left_x", "pointer.move_x", invert=True),
            ),
            trigger_bindings=(
                TriggerBinding(UIMode.CONSOLE_GAME, "left", "game.aim"),
            ),
        )

    def test_button_mapping_is_mode_specific(self):
        self.input.apply_button_event(ButtonEvent("A", True, 100))
        self.input.apply_button_event(ButtonEvent("B", True, 120))
        console = self.profile.map_state(UIMode.CONSOLE_GAME, self.input)
        computer = self.profile.map_state(UIMode.COMPUTER, self.input)
        self.assertEqual(console["buttons"], {"ui.confirm": True, "ui.menu": False})
        self.assertEqual(
            computer["buttons"],
            {"ui.enter": True, "ui.system_menu": False},
        )

    def test_multiple_buttons_can_map_to_one_action_with_or_semantics(self):
        self.input.apply_button_event(ButtonEvent("A", True, 100))
        self.assertTrue(
            self.profile.map_state(UIMode.COMPUTER, self.input)["buttons"]["ui.enter"]
        )

    def test_axis_mapping_can_invert_direction(self):
        self.input.apply_axis_event(AxisEvent("left_x", 0.5, 100))
        console = self.profile.map_state(UIMode.CONSOLE_GAME, self.input)
        computer = self.profile.map_state(UIMode.COMPUTER, self.input)
        self.assertAlmostEqual(console["axes"]["game.move_x"], 0.4565217391304348)
        self.assertAlmostEqual(computer["axes"]["pointer.move_x"], -0.4565217391304348)

    def test_missing_axis_and_trigger_values_default_to_neutral(self):
        result = self.profile.map_state(UIMode.CONSOLE_GAME, self.input)
        self.assertEqual(result["axes"], {"game.move_x": 0.0})
        self.assertEqual(result["triggers"], {"game.aim": 0.0})

    def test_trigger_mapping_preserves_normalized_value(self):
        self.input.apply_trigger_event(TriggerEvent("left", 0.65, 100))
        result = self.profile.map_state(UIMode.CONSOLE_GAME, self.input)
        self.assertEqual(result["triggers"], {"game.aim": 0.65})

    def test_unmapped_controls_are_ignored(self):
        self.input.apply_button_event(ButtonEvent("UNMAPPED", True, 100))
        self.input.apply_axis_event(AxisEvent("right_x", 0.8, 110))
        result = self.profile.map_state(UIMode.CONSOLE_GAME, self.input)
        self.assertEqual(result["buttons"]["ui.confirm"], False)
        self.assertEqual(result["axes"], {"game.move_x": 0.0})

    def test_mapping_requires_ready_input(self):
        self.input.set_status(InputDeviceStatus(InputDeviceState.CONNECTED))
        with self.assertRaisesRegex(RuntimeError, "READY"):
            self.profile.map_state(UIMode.CONSOLE_GAME, self.input)

    def test_mapping_rejects_invalid_mode_and_input(self):
        with self.assertRaisesRegex(TypeError, "UIMode"):
            self.profile.map_state("console", self.input)
        with self.assertRaisesRegex(TypeError, "InputState"):
            self.profile.map_state(UIMode.CONSOLE_GAME, None)

    def test_binding_validation(self):
        with self.assertRaisesRegex(ValueError, "Input ID"):
            ButtonBinding(UIMode.COMPUTER, " ", "ui.confirm")
        with self.assertRaisesRegex(TypeError, "UIMode"):
            ButtonBinding("computer", "A", "ui.confirm")
        with self.assertRaisesRegex(TypeError, "boolean"):
            AxisBinding(UIMode.COMPUTER, "left_x", "pointer.x", invert=1)

    def test_profile_rejects_wrong_collection_types_and_duplicates(self):
        with self.assertRaisesRegex(TypeError, "tuple"):
            InputMappingProfile("bad", "Bad", button_bindings=[])
        with self.assertRaisesRegex(ValueError, "Duplicate button source"):
            InputMappingProfile(
                "duplicate",
                "Duplicate",
                button_bindings=(
                    ButtonBinding(UIMode.COMPUTER, "A", "ui.confirm"),
                    ButtonBinding(UIMode.COMPUTER, "A", "ui.cancel"),
                ),
            )
        with self.assertRaisesRegex(ValueError, "Duplicate axis action"):
            InputMappingProfile(
                "duplicate-axis",
                "Duplicate axis",
                axis_bindings=(
                    AxisBinding(UIMode.COMPUTER, "left_x", "pointer.x"),
                    AxisBinding(UIMode.COMPUTER, "right_x", "pointer.x"),
                ),
            )
        with self.assertRaisesRegex(ValueError, "Duplicate trigger action"):
            InputMappingProfile(
                "duplicate-trigger",
                "Duplicate trigger",
                trigger_bindings=(
                    TriggerBinding(UIMode.COMPUTER, "left", "pointer.pressure"),
                    TriggerBinding(UIMode.COMPUTER, "right", "pointer.pressure"),
                ),
            )

    def test_diagnostics_include_profile_and_mode(self):
        result = self.profile.map_state(UIMode.COMPUTER, self.input)
        self.assertEqual(result["profile_id"], "default-layout")
        self.assertEqual(result["mode"], "computer")


if __name__ == "__main__":
    unittest.main()
