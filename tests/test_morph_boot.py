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


if __name__ == "__main__":
    unittest.main()
