import json
import unittest
from pathlib import Path


PROJECT = (
    Path(__file__).resolve().parents[1]
    / "wokwi"
    / "ui_board_matrix"
)


class WokwiMatrixProjectTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.diagram = json.loads(
            (PROJECT / "diagram.json").read_text(encoding="utf-8")
        )
        cls.source = (PROJECT / "src" / "main.cpp").read_text(encoding="utf-8")

    def test_diagram_has_unique_parts(self):
        parts = self.diagram["parts"]
        ids = [part["id"] for part in parts]
        self.assertEqual(len(ids), len(set(ids)))

    def test_diagram_contains_esp32_and_twenty_key_positions(self):
        parts = self.diagram["parts"]
        board = [part for part in parts if part["type"] == "board-esp32-s3-devkitc-1"]
        keypad = [part for part in parts if part["type"] == "wokwi-membrane-keypad"]
        extras = [part for part in parts if part["type"] == "wokwi-pushbutton"]
        self.assertEqual(len(board), 1)
        self.assertEqual(len(keypad), 1)
        self.assertEqual(len(keypad[0]["attrs"]["keys"]), 16)
        self.assertEqual(len(extras), 4)

    def test_all_nine_matrix_gpio_lines_are_connected(self):
        expected = {
            ("keypad:R1", "esp:8"),
            ("keypad:R2", "esp:9"),
            ("keypad:R3", "esp:10"),
            ("keypad:R4", "esp:11"),
            ("extra17:1.l", "esp:12"),
            ("keypad:C1", "esp:13"),
            ("keypad:C2", "esp:14"),
            ("keypad:C3", "esp:21"),
            ("keypad:C4", "esp:15"),
        }
        actual = {(connection[0], connection[1]) for connection in self.diagram["connections"]}
        self.assertTrue(expected.issubset(actual))

    def test_four_extra_buttons_complete_fifth_row(self):
        expected = {
            ("extra17:2.l", "esp:13"),
            ("extra18:2.l", "esp:14"),
            ("extra19:2.l", "esp:21"),
            ("extra20:2.l", "esp:15"),
        }
        actual = {(connection[0], connection[1]) for connection in self.diagram["connections"]}
        self.assertTrue(expected.issubset(actual))


    def test_every_virtual_key_is_connected_to_its_matrix_row_and_column(self):
        expected = set()
        for row, gpio in enumerate((8, 9, 10, 11)):
            expected.add((f"keypad:R{row + 1}", f"esp:{gpio}"))
        for column, gpio in enumerate((13, 14, 21, 15)):
            expected.add((f"keypad:C{column + 1}", f"esp:{gpio}"))
        for index, gpio in enumerate((13, 14, 21, 15), start=17):
            expected.add((f"extra{index}:1.l", "esp:12"))
            expected.add((f"extra{index}:2.l", f"esp:{gpio}"))

        actual = {
            (connection[0], connection[1])
            for connection in self.diagram["connections"]
        }
        self.assertEqual(actual, expected)

    def test_firmware_uses_same_gpio_assignment_and_debounce(self):
        for fragment in (
            "{8, 9, 10, 11, 12}",
            "{13, 14, 21, 15}",
            "DEBOUNCE_MS = 20",
            "SCAN_INTERVAL_MS = 2",
            "PRESS K",
            "RELEASE K",
        ):
            self.assertIn(fragment, self.source)


if __name__ == "__main__":
    unittest.main()
