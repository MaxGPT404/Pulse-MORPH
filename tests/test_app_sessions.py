import unittest

from simulation.app_sessions import (
    ApplicationDescriptor,
    ApplicationSessionManager,
    ApplicationState,
)
from simulation.morph_boot import MorphSystem
from simulation.ui_modes import UIMode, UIModeController


class ApplicationSessionTests(unittest.TestCase):
    def setUp(self):
        self.system = MorphSystem()
        self.system.boot()
        self.ui = UIModeController(self.system)
        self.ui.set_mode(UIMode.CONSOLE_GAME)
        self.manager = ApplicationSessionManager(self.ui)
        self.game = ApplicationDescriptor(
            "test-game", "Test Game", frozenset({UIMode.CONSOLE_GAME}), True
        )
        self.cross_mode = ApplicationDescriptor(
            "test-app", "Cross-mode App",
            frozenset({UIMode.CONSOLE_GAME, UIMode.COMPUTER}),
        )

    def test_launch_requires_interactive_mode_selection(self):
        ui = UIModeController(MorphSystem())
        ui.system.boot()
        manager = ApplicationSessionManager(ui)
        with self.assertRaisesRegex(RuntimeError, "Select a UI mode"):
            manager.launch(self.game)

    def test_launch_starts_compatible_application(self):
        self.manager.launch(self.game)
        self.assertIs(self.manager.state, ApplicationState.RUNNING)
        self.assertEqual(self.manager.current_app.app_id, "test-game")

    def test_launch_rejects_application_for_another_mode(self):
        self.ui.set_mode(UIMode.COMPUTER)
        with self.assertRaisesRegex(RuntimeError, "does not support mode computer"):
            self.manager.launch(self.game)

    def test_launch_rejects_when_system_is_not_interactive_ready(self):
        self.system.sleep()
        with self.assertRaisesRegex(RuntimeError, "interactive-ready"):
            self.manager.launch(self.game)

    def test_high_performance_app_requires_thermal_readiness(self):
        from simulation.hal import (
            Capability, HardwareAbstractionLayer, HardwareProfile
        )
        profile = HardwareProfile(
            "no-thermal",
            "No thermal test profile",
            frozenset({
                Capability.POWER_CONTROL,
                Capability.DEVICE_DISCOVERY,
                Capability.INPUT,
                Capability.DISPLAY,
            }),
            profile_kind="software_test",
        )
        profile_system = MorphSystem(hal=HardwareAbstractionLayer(profile))
        profile_system.boot()
        ui = UIModeController(profile_system)
        ui.set_mode(UIMode.CONSOLE_GAME)
        manager = ApplicationSessionManager(ui)
        with self.assertRaisesRegex(RuntimeError, "thermal management"):
            manager.launch(self.game)

    def test_only_one_foreground_session_can_run(self):
        self.manager.launch(self.game)
        with self.assertRaisesRegex(RuntimeError, "already active"):
            self.manager.launch(self.cross_mode)

    def test_pause_and_resume_preserve_session(self):
        self.manager.launch(self.game)
        self.manager.pause()
        self.assertIs(self.manager.state, ApplicationState.PAUSED)
        self.manager.resume()
        self.assertIs(self.manager.state, ApplicationState.RUNNING)
        self.assertEqual(self.manager.current_app.app_id, "test-game")

    def test_resume_rejects_incompatible_mode(self):
        self.manager.launch(self.game)
        self.manager.pause()
        self.ui.set_mode(UIMode.COMPUTER)
        with self.assertRaisesRegex(RuntimeError, "does not support mode computer"):
            self.manager.resume()

    def test_switching_to_unsupported_mode_pauses_game(self):
        self.manager.launch(self.game)
        self.assertIs(self.manager.switch_mode(), UIMode.COMPUTER)
        self.assertIs(self.manager.state, ApplicationState.PAUSED)
        self.assertIs(self.manager.switch_mode(), UIMode.CONSOLE_GAME)
        self.assertIs(self.manager.state, ApplicationState.PAUSED)
        self.manager.resume()
        self.assertIs(self.manager.state, ApplicationState.RUNNING)

    def test_cross_mode_app_keeps_running_after_mode_switch(self):
        self.manager.launch(self.cross_mode)
        self.manager.switch_mode()
        self.assertIs(self.manager.state, ApplicationState.RUNNING)
        self.assertIs(self.ui.current_mode, UIMode.COMPUTER)

    def test_stop_is_idempotent(self):
        self.manager.launch(self.game)
        self.assertTrue(self.manager.stop())
        self.assertFalse(self.manager.stop())
        self.assertIs(self.manager.state, ApplicationState.STOPPED)

    def test_failure_is_reported(self):
        self.manager.launch(self.game)
        self.manager.mark_failed("test crash")
        status = self.manager.diagnostics()
        self.assertEqual(status["state"], "failed")
        self.assertEqual(status["last_error"], "test crash")

    def test_invalid_descriptors_and_manager_inputs_are_rejected(self):
        with self.assertRaisesRegex(ValueError, "ID cannot be empty"):
            ApplicationDescriptor("", "App", frozenset({UIMode.COMPUTER}))
        with self.assertRaisesRegex(ValueError, "at least one"):
            ApplicationDescriptor("app", "App", frozenset())
        with self.assertRaisesRegex(TypeError, "frozenset"):
            ApplicationDescriptor("app", "App", {UIMode.COMPUTER})
        with self.assertRaisesRegex(TypeError, "UIModeController"):
            ApplicationSessionManager(None)
        with self.assertRaisesRegex(TypeError, "ApplicationDescriptor"):
            self.manager.launch("game")

    def test_manager_rejects_inconsistent_initial_session_states(self):
        for state in (ApplicationState.RUNNING, ApplicationState.PAUSED):
            with self.subTest(state=state):
                with self.assertRaisesRegex(ValueError, "requires a current app"):
                    ApplicationSessionManager(self.ui, state=state)
        with self.assertRaisesRegex(ValueError, "requires a current app"):
            ApplicationSessionManager(self.ui, state=ApplicationState.FAILED)
        with self.assertRaisesRegex(ValueError, "requires an error"):
            ApplicationSessionManager(
                self.ui, current_app=self.game, state=ApplicationState.FAILED
            )
        with self.assertRaisesRegex(ValueError, "Only a failed"):
            ApplicationSessionManager(
                self.ui, current_app=self.game, last_error="stale"
            )

    def test_failure_requires_an_active_session(self):
        with self.assertRaisesRegex(RuntimeError, "No active application"):
            self.manager.mark_failed("failure")
        self.manager.launch(self.game)
        self.manager.stop()
        with self.assertRaisesRegex(RuntimeError, "No active application"):
            self.manager.mark_failed("failure")

    def test_failure_reason_must_be_non_empty(self):
        self.manager.launch(self.game)
        for value in ("", " ", None):
            with self.subTest(value=value):
                with self.assertRaises(ValueError):
                    self.manager.mark_failed(value)


if __name__ == "__main__":
    unittest.main()
