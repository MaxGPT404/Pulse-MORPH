"""Структурные проверки host-прототипа Slint."""

import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / "ui" / "slint"


class SlintPrototypeManifestTests(unittest.TestCase):
    def test_slint_and_slint_build_versions_are_pinned_together(self):
        manifest = (PROJECT / "Cargo.toml").read_text(encoding="utf-8")
        self.assertIn('slint = "=1.19.1"', manifest)
        self.assertIn('slint-build = "=1.19.1"', manifest)

    def test_build_script_compiles_the_declared_ui_file(self):
        build_script = (PROJECT / "build.rs").read_text(encoding="utf-8")
        self.assertIn('slint_build::compile("ui/main.slint")', build_script)

    def test_ui_declares_both_modes_and_switch_callback(self):
        ui = (PROJECT / "ui" / "main.slint").read_text(encoding="utf-8")
        self.assertIn('callback switch_mode_requested()', ui)
        self.assertIn('"CONSOLE / GAME"', ui)
        self.assertIn("TouchArea", ui)
        mode = (PROJECT / "src" / "mode.rs").read_text(encoding="utf-8")
        self.assertIn('"COMPUTER"', mode)

    def test_rust_application_connects_callback_and_runs_window(self):
        source = (PROJECT / "src" / "main.rs").read_text(encoding="utf-8")
        self.assertIn("on_switch_mode_requested", source)
        self.assertIn("set_mode_label", source)
        self.assertIn("window.run()", source)

    def test_readme_does_not_claim_hardware_validation(self):
        readme = (PROJECT / "README.md").read_text(encoding="utf-8")
        self.assertIn("не проверяет", readme)
        self.assertIn("RK3588S2", readme)


if __name__ == "__main__":
    unittest.main()
