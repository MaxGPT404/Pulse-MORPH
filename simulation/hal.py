"""Minimal software contract between MORPH and a hardware profile.

This is an interface model only. It does not access Linux devices or hardware.
"""

from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from enum import Enum


class Capability(Enum):
    POWER_CONTROL = "power_control"
    DEVICE_DISCOVERY = "device_discovery"
    THERMAL_MANAGEMENT = "thermal_management"
    INPUT = "input"
    DISPLAY = "display"
    SYSTEM_INFO = "system_info"


class UnsupportedCapabilityError(RuntimeError):
    """Raised when a requested function is not provided by the profile."""


@dataclass(frozen=True)
class HardwareProfile:
    profile_id: str
    name: str
    capabilities: frozenset[Capability]
    profile_version: str = "1.0"
    profile_kind: str = "hardware"

    def __post_init__(self) -> None:
        for field_name, value in (
            ("ID", self.profile_id),
            ("name", self.name),
            ("version", self.profile_version),
            ("kind", self.profile_kind),
        ):
            if not isinstance(value, str):
                raise TypeError(f"Hardware profile {field_name} must be a string")
            if not value.strip():
                raise ValueError(f"Hardware profile {field_name} cannot be empty")

        if self.profile_kind not in {"hardware", "software_test"}:
            raise ValueError("Hardware profile kind must be hardware or software_test")

        if not isinstance(self.capabilities, frozenset):
            raise TypeError("Hardware profile capabilities must be a frozenset")

        unknown = [
            capability for capability in self.capabilities
            if not isinstance(capability, Capability)
        ]
        if unknown:
            raise ValueError(f"Unknown hardware capability: {unknown[0]!r}")

    @classmethod
    def from_dict(cls, data: Mapping[str, object]) -> "HardwareProfile":
        """Build a profile from the versioned JSON-compatible representation."""
        if not isinstance(data, Mapping):
            raise TypeError("Hardware profile data must be a mapping")
        if any(not isinstance(key, str) for key in data):
            raise TypeError("Hardware profile field names must be strings")

        expected = {
            "schema_version", "profile_id", "name", "profile_version",
            "profile_kind", "capabilities",
        }
        missing = expected - set(data)
        extra = set(data) - expected
        if missing:
            raise ValueError(f"Missing hardware profile fields: {', '.join(sorted(missing))}")
        if extra:
            raise ValueError(f"Unknown hardware profile fields: {', '.join(sorted(extra))}")

        schema_version = data["schema_version"]
        if (
            isinstance(schema_version, bool)
            or not isinstance(schema_version, int)
            or schema_version != 1
        ):
            raise ValueError("Unsupported hardware profile schema version")

        raw_capabilities = data["capabilities"]
        if not isinstance(raw_capabilities, list):
            raise TypeError("Hardware profile capabilities must be a list")
        if any(not isinstance(item, str) for item in raw_capabilities):
            raise TypeError("Hardware profile capability names must be strings")
        if len(raw_capabilities) != len(set(raw_capabilities)):
            raise ValueError("Hardware profile capabilities must be unique")

        capabilities_by_name = {
            capability.value: capability for capability in Capability
        }
        unknown_names = set(raw_capabilities) - set(capabilities_by_name)
        if unknown_names:
            raise ValueError(
                f"Unknown hardware capabilities: {', '.join(sorted(unknown_names))}"
            )

        return cls(
            profile_id=data["profile_id"],
            name=data["name"],
            profile_version=data["profile_version"],
            profile_kind=data["profile_kind"],
            capabilities=frozenset(
                capabilities_by_name[item] for item in raw_capabilities
            ),
        )

    def to_dict(self) -> dict[str, object]:
        """Return a stable JSON-compatible profile representation."""
        return {
            "schema_version": 1,
            "profile_id": self.profile_id,
            "name": self.name,
            "profile_version": self.profile_version,
            "profile_kind": self.profile_kind,
            "capabilities": list(
                sorted(capability.value for capability in self.capabilities)
            ),
        }


class HardwareAbstractionLayer:
    """Reports hardware capabilities without depending on a specific board."""

    def __init__(self, profile: HardwareProfile) -> None:
        if not isinstance(profile, HardwareProfile):
            raise TypeError("HAL profile must be a HardwareProfile")
        self.profile = profile

    @staticmethod
    def _validate_capability(capability: Capability) -> None:
        if not isinstance(capability, Capability):
            raise TypeError("Capability must be a Capability enum value")

    def supports(self, capability: Capability) -> bool:
        self._validate_capability(capability)
        return capability in self.profile.capabilities

    def require(self, capability: Capability) -> None:
        self._validate_capability(capability)
        if not self.supports(capability):
            raise UnsupportedCapabilityError(
                f"Profile {self.profile.profile_id} "
                f"does not support {capability.value}"
            )

    def available_capabilities(self) -> tuple[str, ...]:
        return tuple(
            sorted(capability.value for capability in self.profile.capabilities)
        )

    def missing_capabilities(
        self, required: Iterable[Capability]
    ) -> tuple[str, ...]:
        if isinstance(required, (str, bytes)):
            raise TypeError("Required capabilities must be an iterable of Capability")
        try:
            required_items = tuple(required)
        except TypeError as error:
            raise TypeError(
                "Required capabilities must be an iterable of Capability"
            ) from error

        for capability in required_items:
            self._validate_capability(capability)

        return tuple(sorted({
            capability.value
            for capability in required_items
            if not self.supports(capability)
        }))

    def describe(self) -> dict[str, object]:
        return {
            "profile_id": self.profile.profile_id,
            "name": self.profile.name,
            "profile_version": self.profile.profile_version,
            "profile_kind": self.profile.profile_kind,
            "capabilities": list(self.available_capabilities()),
        }
