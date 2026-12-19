import unittest

from simulation.morph_boot import MorphSystem
from simulation.power_manager import PowerState
from simulation.ui_modes import UIMode, UIModeController


class UIModeControllerTests(unittest.TestCase):
    def setUp(self):
        self.system = MorphSystem()
        self.controller = UIModeController(self.system)

    def test_mode_switching_requires_interactive_ready(self):
        with self.assertRaisesRegex(RuntimeError, "interactive-ready"):
            self.controller.set_mode(UIMode.CONSOLE_GAME)

    def test_initial_mode_is_unselected(self):
        self.system.boot()
        self.assertIsNone(self.controller.current_mode)
        self.assertTrue(self.controller.can_switch)

    def test_set_mode_and_toggle_between_modes(self):
        self.system.boot()
        self.assertTrue(self.controller.set_mode(UIMode.CONSOLE_GAME))
        self.assertIs(self.controller.current_mode, UIMode.CONSOLE_GAME)
        self.assertIs(self.controller.switch_mode(), UIMode.COMPUTER)
        self.assertIs(self.controller.current_mode, UIMode.COMPUTER)
        self.assertIs(self.controller.switch_mode(), UIMode.CONSOLE_GAME)

    def test_setting_current_mode_is_idempotent(self):
        self.system.boot()
        self.controller.set_mode(UIMode.COMPUTER)
        self.assertFalse(self.controller.set_mode(UIMode.COMPUTER))

    def test_mode_switch_does_not_restart_or_power_cycle_system(self):
        self.system.boot()
        started_before = list(self.system.started)
        state_before = self.system.power.state
        self.controller.set_mode(UIMode.CONSOLE_GAME)
        self.controller.switch_mode()

        self.assertEqual(self.system.started, started_before)
        self.assertIs(self.system.power.state, state_before)
        self.assertTrue(self.system.ready)

    def test_switch_is_blocked_while_sleeping_and_resumes_after_wake(self):
        self.system.boot()
        self.controller.set_mode(UIMode.CONSOLE_GAME)
        self.system.sleep()
        with self.assertRaisesRegex(RuntimeError, "interactive-ready"):
            self.controller.switch_mode()

        self.system.wake()
        self.assertIs(self.controller.switch_mode(), UIMode.COMPUTER)

    def test_mode_selection_is_blocked_for_headless_profile(self):
        from simulation.hal import Capability, HardwareAbstractionLayer, HardwareProfile

        profile = HardwareProfile(
            "headless",
            "Headless test",
            frozenset({
                Capability.POWER_CONTROL,
                Capability.DEVICE_DISCOVERY,
                Capability.THERMAL_MANAGEMENT,
            }),
            profile_kind="software_test",
        )
        system = MorphSystem(hal=HardwareAbstractionLayer(profile))
        system.boot()
        controller = UIModeController(system)
        self.assertTrue(system.ready)
        self.assertFalse(system.interactive_ready)
        with self.assertRaisesRegex(RuntimeError, "interactive-ready"):
            controller.set_mode(UIMode.COMPUTER)

    def test_invalid_mode_and_controller_inputs_are_rejected(self):
        with self.assertRaisesRegex(TypeError, "MorphSystem"):
            UIModeController(None)
        with self.assertRaisesRegex(TypeError, "UIMode"):
            self.controller.set_mode("computer")
        with self.assertRaisesRegex(TypeError, "Current mode"):
            UIModeController(self.system, current_mode="computer")

    def test_switch_requires_initial_mode(self):
        self.system.boot()
        with self.assertRaisesRegex(RuntimeError, "No UI mode"):
            self.controller.switch_mode()

    def test_diagnostics_show_current_mode_and_capability(self):
        self.system.boot()
        self.controller.set_mode(UIMode.CONSOLE_GAME)
        status = self.controller.diagnostics()
        self.assertEqual(status["current_mode"], "console_game")
        self.assertTrue(status["can_switch"])
        self.assertTrue(status["system_ready"])
        self.assertTrue(status["interactive_ready"])


if __name__ == "__main__":
    unittest.main()
