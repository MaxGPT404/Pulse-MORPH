"""Minimal software contract between MORPH and a hardware profile.

This is an interface model only. It does not access Linux devices or hardware.
"""

from dataclasses import dataclass
from enum import Enum
from typing import Iterable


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

    def __post_init__(self) -> None:
        for field_name, value in (
            ("ID", self.profile_id),
            ("name", self.name),
            ("version", self.profile_version),
        ):
            if not isinstance(value, str):
                raise TypeError(f"Hardware profile {field_name} must be a string")
            if not value.strip():
                raise ValueError(f"Hardware profile {field_name} cannot be empty")

        if not isinstance(self.capabilities, frozenset):
            raise TypeError("Hardware profile capabilities must be a frozenset")

        unknown = [
            capability for capability in self.capabilities
            if not isinstance(capability, Capability)
        ]
        if unknown:
            raise ValueError(f"Unknown hardware capability: {unknown[0]!r}")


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
            "capabilities": list(self.available_capabilities()),
        }
