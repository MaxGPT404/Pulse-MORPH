import unittest

from simulation.hal import Capability, HardwareAbstractionLayer, HardwareProfile
from simulation.morph_boot import BOOT_ORDER, MorphSystem
from simulation.power_manager import PowerState


class MorphBootTests(unittest.TestCase):
    def test_system_reaches_ready_state(self):
        morph = MorphSystem()
        morph.boot()

        self.assertTrue(morph.ready)
        self.assertEqual(tuple(morph.started), BOOT_ORDER)
        self.assertIs(morph.power.state, PowerState.ON)

    def test_components_must_start_in_order(self):
        morph = MorphSystem()
        morph.power.power_on()

        with self.assertRaisesRegex(RuntimeError, "expected power"):
            morph.start("compute")

        self.assertEqual(morph.started, [])

    def test_components_cannot_start_when_system_is_off(self):
        morph = MorphSystem()

        with self.assertRaisesRegex(RuntimeError, "unless MORPH is booting"):
            morph.start("power")

        self.assertEqual(morph.started, [])

    def test_unknown_component_is_rejected(self):
        morph = MorphSystem()
        morph.power.power_on()

        with self.assertRaisesRegex(ValueError, "Unknown component"):
            morph.start("teleporter")

    def test_system_is_not_ready_before_boot(self):
        morph = MorphSystem()
        self.assertFalse(morph.ready)
        self.assertIs(morph.power.state, PowerState.OFF)

    def test_system_can_sleep_and_wake(self):
        morph = MorphSystem()
        morph.boot()

        morph.sleep()
        self.assertFalse(morph.ready)
        self.assertIs(morph.power.state, PowerState.SLEEP)

        morph.wake()
        self.assertTrue(morph.ready)
        self.assertIs(morph.power.state, PowerState.ON)

    def test_system_can_shut_down_completely(self):
        morph = MorphSystem()
        morph.boot()
        morph.shutdown()

        self.assertFalse(morph.ready)
        self.assertIs(morph.power.state, PowerState.OFF)
        status = morph.diagnostics()
        self.assertEqual(status["initialized_components"], [])
        self.assertEqual(status["next_component"], "power")
        self.assertIsNone(status["failed_component"])
        self.assertIsNone(status["boot_error"])

    def test_system_can_shut_down_while_sleeping(self):
        morph = MorphSystem()
        morph.boot()
        morph.sleep()
        morph.shutdown()
        self.assertIs(morph.power.state, PowerState.OFF)

    def test_system_can_restart_after_shutdown(self):
        morph = MorphSystem()
        morph.boot()
        morph.shutdown()
        morph.boot()

        self.assertTrue(morph.ready)
        self.assertEqual(tuple(morph.started), BOOT_ORDER)
        self.assertIs(morph.power.state, PowerState.ON)
        self.assertIsNone(morph.failed_component)

    def test_system_cannot_boot_while_already_running(self):
        morph = MorphSystem()
        morph.boot()

        with self.assertRaisesRegex(RuntimeError, "unless MORPH is off"):
            morph.boot()

        self.assertTrue(morph.ready)

    def test_boot_failure_stops_startup_and_shuts_down(self):
        class BrokenMorph(MorphSystem):
            def start(self, component):
                if component == "peripherals":
                    raise RuntimeError("peripheral initialization error")
                super().start(component)

        morph = BrokenMorph()

        with self.assertRaisesRegex(RuntimeError, "Boot failed at peripherals"):
            morph.boot()

        self.assertEqual(morph.started, ["power", "compute", "kernel"])
        self.assertIs(morph.power.state, PowerState.OFF)
        self.assertFalse(morph.ready)
        self.assertEqual(morph.failed_component, "peripherals")
        self.assertEqual(morph.boot_error, "peripheral initialization error")

    def test_diagnostics_show_initial_state(self):
        morph = MorphSystem()
        status = morph.diagnostics()

        self.assertEqual(status["power_state"], "off")
        self.assertEqual(status["initialized_components"], [])
        self.assertEqual(status["next_component"], "power")
        self.assertIsNone(status["failed_component"])
        self.assertIsNone(status["boot_error"])
        self.assertEqual(
            status["hardware_profile"]["profile_id"], "morph-software-test"
        )
        self.assertEqual(
            status["hardware_profile"]["profile_kind"], "software_test"
        )
        self.assertFalse(status["ready"])

    def test_diagnostics_show_boot_progress(self):
        morph = MorphSystem()
        morph.power.power_on()
        morph.start("power")
        morph.start("compute")

        status = morph.diagnostics()
        self.assertEqual(status["initialized_components"], ["power", "compute"])
        self.assertEqual(status["next_component"], "kernel")
        self.assertFalse(status["ready"])

    def test_diagnostics_show_ready_system_and_profile(self):
        morph = MorphSystem()
        morph.boot()

        status = morph.diagnostics()
        self.assertEqual(status["power_state"], "on")
        self.assertIsNone(status["next_component"])
        self.assertEqual(
            status["hardware_profile"]["profile_version"], "1.0"
        )
        self.assertTrue(status["ready"])
        self.assertTrue(status["interactive_ready"])
        self.assertTrue(status["high_performance_ready"])

    def test_optional_capabilities_can_be_missing(self):
        profile = HardwareProfile(
            "minimal-test",
            "Minimal Test Profile",
            frozenset({
                Capability.POWER_CONTROL,
                Capability.DEVICE_DISCOVERY,
                Capability.SYSTEM_INFO,
            }),
        )
        morph = MorphSystem(hal=HardwareAbstractionLayer(profile))
        morph.boot()

        status = morph.diagnostics()
        self.assertTrue(morph.ready)
        self.assertFalse(morph.interactive_ready)
        self.assertFalse(status["interactive_ready"])
        self.assertEqual(
            status["missing_optional_capabilities"],
            ["display", "input", "thermal_management"],
        )

    def test_missing_device_discovery_blocks_operational_boot(self):
        profile = HardwareProfile(
            "no-discovery",
            "Profile without device discovery",
            frozenset({
                Capability.POWER_CONTROL,
                Capability.INPUT,
                Capability.DISPLAY,
                Capability.THERMAL_MANAGEMENT,
            }),
        )
        morph = MorphSystem(hal=HardwareAbstractionLayer(profile))
        with self.assertRaisesRegex(RuntimeError, "hardware_profile"):
            morph.boot()
        self.assertFalse(morph.ready)
        self.assertEqual(
            morph.diagnostics()["missing_critical_capabilities"],
            ["device_discovery"],
        )

    def test_missing_thermal_management_blocks_high_performance_only(self):
        profile = HardwareProfile(
            "no-thermal",
            "Profile without thermal management",
            frozenset({
                Capability.POWER_CONTROL,
                Capability.DEVICE_DISCOVERY,
                Capability.INPUT,
                Capability.DISPLAY,
            }),
        )
        morph = MorphSystem(hal=HardwareAbstractionLayer(profile))
        morph.boot()
        self.assertTrue(morph.ready)
        self.assertTrue(morph.interactive_ready)
        self.assertFalse(morph.high_performance_ready)
        self.assertEqual(
            morph.diagnostics()["missing_performance_capabilities"],
            ["thermal_management"],
        )

    def test_missing_critical_capability_blocks_boot(self):
        profile = HardwareProfile(
            "incomplete-test",
            "Incomplete Test Profile",
            frozenset({Capability.INPUT, Capability.DISPLAY}),
        )
        morph = MorphSystem(hal=HardwareAbstractionLayer(profile))

        with self.assertRaisesRegex(RuntimeError, "hardware_profile"):
            morph.boot()

        self.assertFalse(morph.ready)
        self.assertEqual(morph.failed_component, "hardware_profile")
        self.assertIs(morph.power.state, PowerState.OFF)

    def test_status_report_is_readable(self):
        morph = MorphSystem()
        morph.boot()
        report = morph.status_report()

        self.assertIn("MORPH STATUS", report)
        self.assertIn("Power: on", report)
        self.assertIn("Profile: morph-software-test", report)
        self.assertIn("Missing optional capabilities: none", report)
        self.assertIn("System ready: YES", report)
        self.assertIn("Interactive ready: YES", report)
        self.assertIn("High-performance ready: YES", report)

    def test_status_report_shows_boot_failure(self):
        class BrokenMorph(MorphSystem):
            def start(self, component):
                if component == "kernel":
                    raise RuntimeError("kernel failed")
                super().start(component)

        morph = BrokenMorph()
        with self.assertRaises(RuntimeError):
            morph.boot()

        report = morph.status_report()
        self.assertIn("Failed component: kernel", report)
        self.assertIn("Boot error: kernel failed", report)
        self.assertIn("System ready: NO", report)


if __name__ == "__main__":
    unittest.main()
