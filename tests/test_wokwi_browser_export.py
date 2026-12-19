import json
import re
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / "wokwi" / "ui_board_matrix"
EXPORTER = ROOT / "tools" / "export_wokwi_browser.py"
SCENARIO = PROJECT / "test" / "matrix_inputs.test.yaml"


class WokwiBrowserExportTests(unittest.TestCase):
    def test_browser_bundle_is_current(self):
        result = subprocess.run(
            [sys.executable, str(EXPORTER), "--check"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_browser_sketch_is_self_contained(self):
        sketch = (
            PROJECT / "browser" / "sketch.ino"
        ).read_text(encoding="utf-8")
        self.assertIn("class MatrixDebouncer", sketch)
        self.assertIn("void setup()", sketch)
        self.assertIn("void loop()", sketch)
        self.assertNotIn('#include "matrix_debouncer.h"', sketch)

    def test_automation_scenario_targets_existing_buttons_and_events(self):
        diagram = json.loads((PROJECT / "diagram.json").read_text(encoding="utf-8"))
        part_ids = {part["id"] for part in diagram["parts"]}
        scenario = SCENARIO.read_text(encoding="utf-8")

        targets = set(re.findall(r"part-id:\\s*([A-Za-z0-9_-]+)", scenario))
        self.assertEqual(targets, {"extra17", "extra18", "extra19", "extra20"})
        self.assertTrue(targets.issubset(part_ids))

        for key in range(17, 21):
            self.assertIn(f"PRESS K{key}", scenario)
            self.assertIn(f"RELEASE K{key}", scenario)
        self.assertIn("name: pressed", scenario)
        self.assertIn("value: 1", scenario)
        self.assertIn("value: 0", scenario)


if __name__ == "__main__":
    unittest.main()
