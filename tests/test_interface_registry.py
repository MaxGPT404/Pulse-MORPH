"""Проверки структуры реестра аппаратных интерфейсов MORPH."""

import json
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
REGISTRY_PATH = ROOT / "hardware" / "реестр-интерфейсов.json"
ALLOWED_STATUSES = {
    "подтверждено документацией",
    "логический кандидат",
    "требует стендовой проверки",
    "не определено",
}


class InterfaceRegistryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with REGISTRY_PATH.open("r", encoding="utf-8") as file:
            cls.registry = json.load(file)

        cls.boards = {
            board["id"]: board
            for board in cls.registry["boards"]
        }
        cls.connections = cls.registry["connections"]

    def test_registry_has_version_and_purpose(self):
        self.assertEqual(self.registry["schema_version"], 1)
        self.assertTrue(self.registry["purpose"])

    def test_board_ids_are_unique(self):
        ids = [board["id"] for board in self.registry["boards"]]
        self.assertEqual(len(ids), len(set(ids)))

    def test_connection_ids_are_unique(self):
        ids = [connection["id"] for connection in self.connections]
        self.assertEqual(len(ids), len(set(ids)))

    def test_every_connection_references_known_boards(self):
        for connection in self.connections:
            with self.subTest(connection=connection["id"]):
                self.assertIn(connection["from"], self.boards)
                self.assertIn(connection["to"], self.boards)

    def test_every_connection_has_a_valid_status_and_evidence(self):
        for connection in self.connections:
            with self.subTest(connection=connection["id"]):
                self.assertIn(connection["status"], ALLOWED_STATUSES)
                self.assertTrue(connection["evidence"])
                self.assertTrue(connection["constraints"])
                self.assertTrue(connection["sources"])

    def test_source_links_are_https(self):
        for connection in self.connections:
            for source in connection["sources"]:
                with self.subTest(connection=connection["id"], source=source):
                    self.assertTrue(source.startswith("https://"))

    def test_unverified_electrical_details_are_not_fabricated(self):
        for connection in self.connections:
            electrical = connection["electrical"]
            with self.subTest(connection=connection["id"]):
                self.assertIsNone(electrical["voltage"])
                self.assertIsNone(electrical["current"])
                self.assertIsNone(electrical["connector"])
                self.assertIsNone(electrical["pinout"])

    def test_io_board_input_and_module_vcc_sysin_are_separate(self):
        io_input = next(
            item for item in self.connections
            if item["id"] == "power_compute_io_input"
        )
        module_input = next(
            item for item in self.connections
            if item["id"] == "power_compute_module_vcc_sysin"
        )
        self.assertEqual(io_input["to"], "compute_io")
        self.assertEqual(module_input["to"], "compute_module")
        self.assertNotEqual(io_input["interface"], module_input["interface"])
        self.assertIn("12 В", " ".join(io_input["evidence"]))
        self.assertIn("4 В, 3 А", " ".join(module_input["evidence"]))

    def test_required_architecture_rules_are_present(self):
        rules = self.registry["design_rules"]
        self.assertTrue(any("VCC_SYSIN" in rule and "IO Board" in rule for rule in rules))
        self.assertTrue(any("VBUS" in rule for rule in rules))
        self.assertTrue(any("номера контактов" in rule for rule in rules))

    def test_registry_contains_core_connections(self):
        ids = {connection["id"] for connection in self.connections}
        required = {
            "compute_ui_usb_hid",
            "power_compute_io_input",
            "power_compute_module_vcc_sysin",
            "power_ui_supply",
            "compute_display",
            "compute_camera",
            "compute_storage_pcie",
            "compute_audio_i2s",
        }
        self.assertTrue(required.issubset(ids))


if __name__ == "__main__":
    unittest.main()
