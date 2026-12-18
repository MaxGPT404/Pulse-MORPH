import importlib.util
import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("update_progress", ROOT / "tools" / "update_progress.py")
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)

class ProgressDashboardTests(unittest.TestCase):
    def setUp(self):
        self.data = json.loads((ROOT / "hardware" / "project-progress.json").read_text(encoding="utf-8"))

    def test_weights_total_one_hundred(self):
        self.assertEqual(sum(p["weight"] for p in self.data["phases"]), 100)

    def test_progress_is_weighted_and_bounded(self):
        summary, report = MODULE.render(self.data)
        self.assertIn("Общий прогресс: 20%", summary)
        self.assertIn("## Блокировки", report)

    def test_invalid_weight_total_is_rejected(self):
        self.data["phases"][0]["weight"] += 1
        with self.assertRaises(ValueError):
            MODULE.render(self.data)

    def test_invalid_completion_is_rejected(self):
        self.data["phases"][0]["completion"] = 101
        with self.assertRaises(ValueError):
            MODULE.render(self.data)

if __name__ == "__main__":
    unittest.main()
