import unittest

from simulation.app_sessions import (
    ApplicationDescriptor,
    ApplicationSessionManager,
)
from simulation.input_events import (
    InputDeviceState,
    InputDeviceStatus,
    InputState,
)
from simulation.morph_boot import MorphSystem
from simulation.ui_modes import UIMode, UIModeController
from simulation.morph_diagnostics import build_diagnostic_snapshot


class MorphDiagnosticsTests(unittest.TestCase):
    def setUp(self):
        self.system = MorphSystem()
        self.system.boot()
        self.ui = UIModeController(self.system)
        self.ui.set_mode(UIMode.CONSOLE_GAME)
        self.input = InputState()
        self.input.set_status(InputDeviceStatus(InputDeviceState.READY))
        self.app = ApplicationSessionManager(self.ui)

    def test_complete_software_snapshot_has_no_warnings(self):
        self.app.launch(ApplicationDescriptor(
            "test-app", "Test App",
            frozenset({UIMode.CONSOLE_GAME, UIMode.COMPUTER}),
        ))
        snapshot = build_diagnostic_snapshot(
            self.system, self.ui, self.app, self.input
        )
        self.assertEqual(snapshot["warning_count"], 0)
        self.assertEqual(snapshot["warnings"], [])
        self.assertEqual(snapshot["ui"]["current_mode"], "console_game")
        self.assertEqual(snapshot["application"]["state"], "running")
        self.assertEqual(snapshot["input"]["state"], "ready")

    def test_unready_input_is_reported_when_system_is_interactive(self):
        self.input.set_status(InputDeviceStatus(
            InputDeviceState.ERROR, error_code="LINK_LOST"
        ))
        snapshot = build_diagnostic_snapshot(
            self.system, self.ui, self.app, self.input
        )
        self.assertEqual(snapshot["warnings"], ["input_device_not_ready"])
        self.assertEqual(snapshot["input"]["error_code"], "LINK_LOST")

    def test_running_application_is_reported_after_system_sleeps(self):
        self.app.launch(ApplicationDescriptor(
            "test-app", "Test App", frozenset({UIMode.CONSOLE_GAME})
        ))
        self.system.sleep()
        snapshot = build_diagnostic_snapshot(
            self.system, self.ui, self.app, self.input
        )
        self.assertIn(
            "application_running_without_interactive_readiness",
            snapshot["warnings"],
        )
        self.assertIn(
            "ui_mode_selected_without_interactive_readiness",
            snapshot["warnings"],
        )

    def test_running_application_in_wrong_mode_is_reported(self):
        self.app.launch(ApplicationDescriptor(
            "game", "Game", frozenset({UIMode.CONSOLE_GAME})
        ))
        self.ui.current_mode = UIMode.COMPUTER
        snapshot = build_diagnostic_snapshot(
            self.system, self.ui, self.app, self.input
        )
        self.assertIn(
            "application_running_in_unsupported_ui_mode",
            snapshot["warnings"],
        )

    def test_invalid_component_relationships_are_rejected(self):
        other = MorphSystem()
        other.boot()
        with self.assertRaisesRegex(ValueError, "different MorphSystem"):
            build_diagnostic_snapshot(other, self.ui)
        other_ui = UIModeController(other)
        with self.assertRaisesRegex(ValueError, "supplied UI controller"):
            build_diagnostic_snapshot(self.system, self.ui, self.app, self.input)
            build_diagnostic_snapshot(self.system, other_ui, self.app, self.input)

    def test_invalid_inputs_are_rejected(self):
        with self.assertRaisesRegex(TypeError, "MorphSystem"):
            build_diagnostic_snapshot(None)
        with self.assertRaisesRegex(TypeError, "UIModeController"):
            build_diagnostic_snapshot(self.system, ui="ui")
        with self.assertRaisesRegex(TypeError, "InputState"):
            build_diagnostic_snapshot(self.system, input_state={})

    def test_optional_sections_can_be_omitted(self):
        snapshot = build_diagnostic_snapshot(self.system)
        self.assertIsNone(snapshot["ui"])
        self.assertIsNone(snapshot["application"])
        self.assertIsNone(snapshot["input"])
        self.assertEqual(snapshot["warnings"], [])


if __name__ == "__main__":
    unittest.main()
