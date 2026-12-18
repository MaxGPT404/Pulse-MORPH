import json
import unittest
from pathlib import Path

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
    def test_repository_example_profile_loads_through_the_schema(self):
        root = Path(__file__).resolve().parents[1]
        example_path = (
            root / "hardware" / "input-mappings" / "morph-generic-example.json"
        )
        with example_path.open(encoding="utf-8") as file:
            data = json.load(file)

        profile = InputMappingProfile.from_dict(data)
        self.assertEqual(profile.profile_id, "morph-generic-example")
        self.assertEqual(len(profile.button_bindings), 4)
        self.assertEqual(len(profile.axis_bindings), 2)
        self.assertEqual(len(profile.trigger_bindings), 2)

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

    def test_profile_serialization_round_trip(self):
        serialized = self.profile.to_dict()
        restored = InputMappingProfile.from_dict(serialized)
        self.assertEqual(restored, self.profile)
        self.assertEqual(restored.to_dict(), serialized)

    def test_serialization_is_stable_and_sorted(self):
        serialized = self.profile.to_dict()
        self.assertEqual(
            [item["input_id"] for item in serialized["button_bindings"]],
            ["A", "B", "START", "A", "START"],
        )

    def test_profile_loader_rejects_invalid_schema_and_fields(self):
        base = self.profile.to_dict()
        invalid_version = dict(base, schema_version=True)
        with self.assertRaisesRegex(ValueError, "schema version"):
            InputMappingProfile.from_dict(invalid_version)

        unknown_field = dict(base, unexpected=True)
        with self.assertRaisesRegex(ValueError, "Unknown input mapping profile"):
            InputMappingProfile.from_dict(unknown_field)

        missing_field = dict(base)
        del missing_field["name"]
        with self.assertRaisesRegex(ValueError, "Missing input mapping profile"):
            InputMappingProfile.from_dict(missing_field)

    def test_profile_loader_rejects_invalid_binding_records(self):
        base = self.profile.to_dict()
        bad_mode = dict(base)
        bad_mode["button_bindings"] = [dict(base["button_bindings"][0], mode="desktop")]
        with self.assertRaisesRegex(ValueError, "Unknown UI mode"):
            InputMappingProfile.from_dict(bad_mode)

        bad_fields = dict(base)
        bad_fields["axis_bindings"] = [
            dict(base["axis_bindings"][0], extra="not allowed")
        ]
        with self.assertRaisesRegex(ValueError, "invalid fields"):
            InputMappingProfile.from_dict(bad_fields)

        bad_invert = dict(base)
        bad_invert["axis_bindings"] = [
            dict(base["axis_bindings"][0], invert="yes")
        ]
        with self.assertRaisesRegex(TypeError, "boolean"):
            InputMappingProfile.from_dict(bad_invert)

    def test_profile_loader_requires_lists_for_bindings(self):
        base = self.profile.to_dict()
        base["button_bindings"] = ()
        with self.assertRaisesRegex(TypeError, "must be a list"):
            InputMappingProfile.from_dict(base)

    def test_profile_loader_rejects_non_mapping_input(self):
        with self.assertRaisesRegex(TypeError, "must be a mapping"):
            InputMappingProfile.from_dict(None)

    def test_diagnostics_include_profile_and_mode(self):
        result = self.profile.map_state(UIMode.COMPUTER, self.input)
        self.assertEqual(result["profile_id"], "default-layout")
        self.assertEqual(result["mode"], "computer")


if __name__ == "__main__":
    unittest.main()
