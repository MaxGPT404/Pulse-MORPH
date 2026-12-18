"""Тесты расчётной модели энергопотребления MORPH."""

import unittest

from simulation.energy_budget import (
    required_load_energy,
    required_nominal_battery_energy,
    runtime_hours,
)


class EnergyBudgetTests(unittest.TestCase):
    def test_load_energy(self):
        self.assertEqual(required_load_energy(8, 2), 16)
        self.assertEqual(required_load_energy(10, 4), 40)

    def test_nominal_energy_uses_explicit_efficiency_and_usable_fraction(self):
        result = required_nominal_battery_energy(10, 4, 0.8, 0.75)
        self.assertAlmostEqual(result, 66.6666666667)

    def test_runtime_is_inverse_of_average_load(self):
        self.assertAlmostEqual(runtime_hours(40, 0.8, 0.75, 12), 2)

    def test_zero_or_negative_load_inputs_are_rejected(self):
        for power, hours in ((0, 2), (-1, 2), (5, 0), (5, -1)):
            with self.subTest(power=power, hours=hours):
                with self.assertRaises(ValueError):
                    required_load_energy(power, hours)

    def test_efficiency_and_usable_fraction_must_be_in_open_closed_unit_interval(self):
        for value in (0, -0.1, 1.01):
            with self.subTest(value=value):
                with self.assertRaises(ValueError):
                    required_nominal_battery_energy(5, 2, value, 0.8)
                with self.assertRaises(ValueError):
                    required_nominal_battery_energy(5, 2, 0.8, value)

    def test_runtime_rejects_invalid_battery_and_load(self):
        for battery, load in ((0, 5), (-1, 5), (10, 0), (10, -1)):
            with self.subTest(battery=battery, load=load):
                with self.assertRaises(ValueError):
                    runtime_hours(battery, 0.9, 0.8, load)

    def test_runtime_rejects_invalid_coefficients(self):
        for efficiency, usable in ((0, 0.8), (0.9, 0), (1.1, 0.8), (0.9, 1.1)):
            with self.subTest(efficiency=efficiency, usable=usable):
                with self.assertRaises(ValueError):
                    runtime_hours(20, efficiency, usable, 5)


if __name__ == "__main__":
    unittest.main()
