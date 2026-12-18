"""Проверка шаблона реестра энергопотребления MORPH."""

import json
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
BUDGET_PATH = ROOT / "hardware" / "энергетический-бюджет.json"


class EnergyBudgetRegistryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with BUDGET_PATH.open("r", encoding="utf-8") as file:
            cls.data = json.load(file)

    def test_registry_identity_and_status(self):
        self.assertEqual(self.data["schema_version"], 1)
        self.assertEqual(self.data["project"], "Pulse MORPH")
        self.assertIn("шаблон", self.data["status"])

    def test_subsystem_ids_are_unique(self):
        ids = [item["id"] for item in self.data["subsystems"]]
        self.assertEqual(len(ids), len(set(ids)))

    def test_required_subsystems_are_present(self):
        ids = {item["id"] for item in self.data["subsystems"]}
        self.assertTrue({
            "compute", "display", "ui", "storage", "wifi_bt",
            "lte_gnss", "audio", "cooling", "conversion",
        }.issubset(ids))

    def test_every_subsystem_has_states_and_status(self):
        for item in self.data["subsystems"]:
            with self.subTest(subsystem=item["id"]):
                self.assertTrue(item["status"])
                self.assertTrue(item["states"])

    def test_unknown_measurements_are_null_not_zero(self):
        template = self.data["data_template"]
        self.assertTrue(template)
        self.assertTrue(all(value is None for value in template.values()))

    def test_scenario_targets_preserve_two_and_four_hour_goals(self):
        scenarios = {item["id"]: item for item in self.data["scenarios"]}
        self.assertEqual(scenarios["demanding"]["target_runtime_h"], 2)
        self.assertEqual(scenarios["mixed"]["target_runtime_h"], 4)
        self.assertIsNone(scenarios["light"]["target_runtime_h"])

    def test_measurement_policy_is_explicit(self):
        policy = " ".join(self.data["measurement_policy"])
        self.assertIn("неизвестное значение нулём", policy)
        self.assertIn("среднюю мощность", policy)


if __name__ == "__main__":
    unittest.main()
