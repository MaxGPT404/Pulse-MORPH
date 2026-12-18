import unittest

from simulation.hal import (
    Capability,
    HardwareAbstractionLayer,
    HardwareProfile,
    UnsupportedCapabilityError,
)


class HardwareAbstractionLayerTests(unittest.TestCase):
    def setUp(self):
        profile = HardwareProfile(
            profile_id="morph-test-board",
            name="MORPH Test Board",
            capabilities=frozenset(
                {Capability.INPUT, Capability.SYSTEM_INFO}
            ),
        )
        self.hal = HardwareAbstractionLayer(profile)

    def test_profile_identity_and_version_are_available(self):
        status = self.hal.describe()
        self.assertEqual(status["profile_id"], "morph-test-board")
        self.assertEqual(status["name"], "MORPH Test Board")
        self.assertEqual(status["profile_version"], "1.0")

    def test_supported_capability_is_detected(self):
        self.assertTrue(self.hal.supports(Capability.INPUT))

    def test_missing_optional_capability_is_reported(self):
        self.assertFalse(self.hal.supports(Capability.DISPLAY))

    def test_require_accepts_supported_capability(self):
        self.hal.require(Capability.INPUT)

    def test_require_rejects_unsupported_capability(self):
        with self.assertRaisesRegex(
            UnsupportedCapabilityError, "does not support display"
        ):
            self.hal.require(Capability.DISPLAY)

    def test_capability_list_is_sorted(self):
        self.assertEqual(
            self.hal.available_capabilities(),
            ("input", "system_info"),
        )

    def test_missing_capabilities_are_reported(self):
        self.assertEqual(
            self.hal.missing_capabilities(
                (Capability.INPUT, Capability.DISPLAY)
            ),
            ("display",),
        )

    def test_missing_capabilities_are_deduplicated(self):
        self.assertEqual(
            self.hal.missing_capabilities(
                (Capability.DISPLAY, Capability.DISPLAY)
            ),
            ("display",),
        )

    def test_description_contains_profile_kind(self):
        self.assertEqual(self.hal.describe()["profile_kind"], "hardware")

    def test_description_contains_capabilities(self):
        self.assertEqual(
            self.hal.describe()["capabilities"],
            ["input", "system_info"],
        )

    def test_empty_profile_id_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "ID cannot be empty"):
            HardwareProfile("", "Test", frozenset())

    def test_empty_profile_name_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "name cannot be empty"):
            HardwareProfile("test", " ", frozenset())

    def test_empty_profile_version_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "version cannot be empty"):
            HardwareProfile("test", "Test", frozenset(), profile_version=" ")

    def test_non_string_profile_fields_are_rejected(self):
        for args in (
            (None, "Test", frozenset()),
            ("test", None, frozenset()),
            ("test", "Test", frozenset(), None),
        ):
            with self.subTest(args=args):
                with self.assertRaises(TypeError):
                    HardwareProfile(*args)

    def test_non_enum_capability_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "Unknown hardware capability"):
            HardwareProfile("test", "Test", frozenset({"mystery"}))

    def test_capabilities_must_be_frozen(self):
        with self.assertRaisesRegex(TypeError, "must be a frozenset"):
            HardwareProfile("test", "Test", {Capability.INPUT})

    def test_hal_rejects_invalid_profile(self):
        with self.assertRaisesRegex(TypeError, "must be a HardwareProfile"):
            HardwareAbstractionLayer(None)

    def test_capability_methods_reject_strings(self):
        for operation in (
            self.hal.supports,
            self.hal.require,
        ):
            with self.subTest(operation=operation.__name__):
                with self.assertRaisesRegex(TypeError, "Capability enum"):
                    operation("display")

    def test_missing_capabilities_rejects_invalid_items(self):
        with self.assertRaisesRegex(TypeError, "Capability enum"):
            self.hal.missing_capabilities((Capability.INPUT, "display"))

    def test_missing_capabilities_rejects_non_iterable(self):
        with self.assertRaisesRegex(TypeError, "iterable of Capability"):
            self.hal.missing_capabilities(None)


if __name__ == "__main__":
    unittest.main()
