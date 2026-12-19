"""Тесты расчётной модели энергопотребления MORPH."""

import unittest

from simulation.energy_budget import (
    aggregate_load_profile,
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

    def test_efficiency_and_usable_fraction_must_be_valid(self):
        for value in (0, -0.1, 1.01, float("nan"), float("inf")):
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

    def test_aggregate_profile_calculates_weighted_average_and_peak_bound(self):
        result = aggregate_load_profile([
            {"id": "compute", "states": [
                {"power_w": 8, "duty_fraction": 0.5},
                {"power_w": 2, "duty_fraction": 0.3},
            ]},
            {"id": "display", "states": [
                {"power_w": 3, "duty_fraction": 1.0},
            ]},
        ])
        self.assertAlmostEqual(result["average_power_w"], 7.6)
        self.assertEqual(result["conservative_peak_upper_bound_w"], 11)

    def test_aggregate_profile_treats_unused_duty_as_off(self):
        result = aggregate_load_profile([
            {"id": "radio", "states": [
                {"power_w": 2, "duty_fraction": 0.25},
            ]},
        ])
        self.assertEqual(result["average_power_w"], 0.5)
        self.assertEqual(result["conservative_peak_upper_bound_w"], 2)

    def test_zero_duty_state_does_not_inflate_peak_bound(self):
        result = aggregate_load_profile([{"id": "display", "states": [
            {"power_w": 0, "duty_fraction": 1.0},
            {"power_w": 9, "duty_fraction": 0.0},
        ]}])
        self.assertEqual(result["average_power_w"], 0)
        self.assertEqual(result["conservative_peak_upper_bound_w"], 0)

    def test_aggregate_profile_rejects_duty_over_one(self):
        with self.assertRaises(ValueError):
            aggregate_load_profile([{"id": "x", "states": [
                {"power_w": 1, "duty_fraction": 0.7},
                {"power_w": 1, "duty_fraction": 0.4},
            ]}])

    def test_aggregate_profile_rejects_invalid_power_and_duty(self):
        invalid_states = [
            {"power_w": -1, "duty_fraction": 0.5},
            {"power_w": float("nan"), "duty_fraction": 0.5},
            {"power_w": 1, "duty_fraction": 1.1},
            {"power_w": 1, "duty_fraction": True},
        ]
        for state in invalid_states:
            with self.subTest(state=state):
                with self.assertRaises(ValueError):
                    aggregate_load_profile([{"id": "x", "states": [state]}])

    def test_aggregate_profile_rejects_duplicate_ids_and_empty_inputs(self):
        with self.assertRaises(ValueError):
            aggregate_load_profile([])
        with self.assertRaises(ValueError):
            aggregate_load_profile([
                {"id": "x", "states": [{"power_w": 1, "duty_fraction": 1}]},
                {"id": "x", "states": [{"power_w": 2, "duty_fraction": 1}]},
            ])


if __name__ == "__main__":
    unittest.main()
