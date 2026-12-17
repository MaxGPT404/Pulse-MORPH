import unittest

from simulation.morph_boot import BOOT_ORDER, MorphSystem


class MorphBootTests(unittest.TestCase):
    def test_system_reaches_ready_state(self):
        morph = MorphSystem()
        morph.boot()

        self.assertTrue(morph.ready)
        self.assertEqual(tuple(morph.started), BOOT_ORDER)

    def test_components_must_start_in_order(self):
        morph = MorphSystem()

        with self.assertRaisesRegex(RuntimeError, "expected power"):
            morph.start("compute")

        self.assertEqual(morph.started, [])

    def test_unknown_component_is_rejected(self):
        morph = MorphSystem()

        with self.assertRaisesRegex(ValueError, "Unknown component"):
            morph.start("teleporter")


if __name__ == "__main__":
    unittest.main()
