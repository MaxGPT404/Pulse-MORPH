"""Minimal software contract between MORPH and a hardware profile.

This is an interface model only. It does not access Linux devices or hardware.
"""

from dataclasses import dataclass
from enum import Enum


class Capability(Enum):
    POWER_CONTROL = "power_control"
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

    def __post_init__(self) -> None:
        if not self.profile_id.strip():
            raise ValueError("Hardware profile ID cannot be empty")
        if not self.name.strip():
            raise ValueError("Hardware profile name cannot be empty")


class HardwareAbstractionLayer:
    """Reports hardware capabilities without depending on a specific board."""

    def __init__(self, profile: HardwareProfile) -> None:
        self.profile = profile

    def supports(self, capability: Capability) -> bool:
        return capability in self.profile.capabilities

    def require(self, capability: Capability) -> None:
        if not self.supports(capability):
            raise UnsupportedCapabilityError(
                f"Profile {self.profile.profile_id} "
                f"does not support {capability.value}"
            )

    def available_capabilities(self) -> tuple[str, ...]:
        return tuple(
            sorted(capability.value for capability in self.profile.capabilities)
        )

    def describe(self) -> dict[str, object]:
        return {
            "profile_id": self.profile.profile_id,
            "name": self.profile.name,
            "capabilities": list(self.available_capabilities()),
        }
