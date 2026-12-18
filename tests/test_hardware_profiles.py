"""Проверки сериализации и структуры аппаратных профилей MORPH."""

import json
import unittest
from pathlib import Path

from simulation.hal import Capability, HardwareProfile
from simulation.morph_boot import default_test_profile


ROOT = Path(__file__).resolve().parents[1]
PROFILE_PATH = ROOT / "hardware" / "profiles" / "morph-software-test.json"


class HardwareProfileSerializationTests(unittest.TestCase):
    def test_test_profile_json_matches_default_software_profile(self):
        with PROFILE_PATH.open("r", encoding="utf-8") as file:
            data = json.load(file)
        profile = HardwareProfile.from_dict(data)
        self.assertEqual(profile.profile_kind, "software_test")
        self.assertEqual(profile.to_dict(), default_test_profile().to_dict())

    def test_profile_round_trip_preserves_capabilities_and_metadata(self):
        profile = HardwareProfile(
            "test-board",
            "Test Board",
            frozenset({Capability.INPUT, Capability.POWER_CONTROL}),
            profile_version="2.1",
        )
        self.assertEqual(HardwareProfile.from_dict(profile.to_dict()), profile)

    def test_unsupported_schema_version_is_rejected(self):
        data = default_test_profile().to_dict()
        data["schema_version"] = 2
        with self.assertRaisesRegex(ValueError, "schema version"):
            HardwareProfile.from_dict(data)

    def test_boolean_schema_version_is_rejected(self):
        data = default_test_profile().to_dict()
        data["schema_version"] = True
        with self.assertRaisesRegex(ValueError, "schema version"):
            HardwareProfile.from_dict(data)

    def test_non_integer_schema_version_is_rejected(self):
        data = default_test_profile().to_dict()
        data["schema_version"] = 1.0
        with self.assertRaisesRegex(ValueError, "schema version"):
            HardwareProfile.from_dict(data)

    def test_missing_and_unknown_fields_are_rejected(self):
        data = default_test_profile().to_dict()
        del data["profile_id"]
        with self.assertRaisesRegex(ValueError, "Missing"):
            HardwareProfile.from_dict(data)

        data = default_test_profile().to_dict()
        data["mystery"] = "value"
        with self.assertRaisesRegex(ValueError, "Unknown"):
            HardwareProfile.from_dict(data)

    def test_capabilities_must_be_a_unique_list_of_known_strings(self):
        base = default_test_profile().to_dict()
        for value in (
            "not-a-list",
            ["input", 1],
            ["input", "input"],
            ["unknown_capability"],
        ):
            data = dict(base)
            data["capabilities"] = value
            with self.subTest(value=value):
                with self.assertRaises((TypeError, ValueError)):
                    HardwareProfile.from_dict(data)

    def test_profile_kind_is_restricted(self):
        data = default_test_profile().to_dict()
        data["profile_kind"] = "imaginary_board"
        with self.assertRaisesRegex(ValueError, "profile kind"):
            HardwareProfile.from_dict(data)

    def test_non_string_field_names_are_rejected(self):
        data = default_test_profile().to_dict()
        data[1] = "invalid"
        with self.assertRaisesRegex(TypeError, "field names must be strings"):
            HardwareProfile.from_dict(data)

    def test_non_mapping_data_is_rejected(self):
        with self.assertRaisesRegex(TypeError, "must be a mapping"):
            HardwareProfile.from_dict([])


if __name__ == "__main__":
    unittest.main()
