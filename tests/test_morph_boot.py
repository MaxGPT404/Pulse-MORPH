import unittest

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

        with self.assertRaisesRegex(RuntimeError, "expected power"):
            morph.start("compute")

        self.assertEqual(morph.started, [])

    def test_unknown_component_is_rejected(self):
        morph = MorphSystem()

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

    def test_system_cannot_boot_while_already_running(self):
        morph = MorphSystem()
        morph.boot()

        with self.assertRaisesRegex(RuntimeError, "unless MORPH is off"):
            morph.boot()

        self.assertTrue(morph.ready)


if __name__ == "__main__":
    unittest.main()
