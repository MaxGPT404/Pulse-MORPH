import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXPORTER = ROOT / "tools" / "export_wokwi_browser.py"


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
            ROOT / "wokwi" / "ui_board_matrix" / "browser" / "sketch.ino"
        ).read_text(encoding="utf-8")
        self.assertIn("class MatrixDebouncer", sketch)
        self.assertIn("void setup()", sketch)
        self.assertIn("void loop()", sketch)
        self.assertNotIn('#include "matrix_debouncer.h"', sketch)


if __name__ == "__main__":
    unittest.main()
