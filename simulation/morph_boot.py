"""Minimal executable model of the MORPH boot and power controls.

This is a software-side prototype, not a hardware emulator.
"""

from dataclasses import dataclass, field

from simulation.hal import (
    Capability,
    HardwareAbstractionLayer,
    HardwareProfile,
    UnsupportedCapabilityError,
)
from simulation.power_manager import PowerManager, PowerState


BOOT_ORDER = (
    "power",
    "compute",
    "kernel",
    "peripherals",
    "pulse_ui",
)

# Only this capability is currently treated as essential for this model.
CRITICAL_CAPABILITIES = (
    Capability.POWER_CONTROL,
    Capability.DEVICE_DISCOVERY,
)
OPTIONAL_CAPABILITIES = (
    Capability.INPUT,
    Capability.DISPLAY,
    Capability.THERMAL_MANAGEMENT,
)
INTERACTIVE_CAPABILITIES = (Capability.INPUT, Capability.DISPLAY)
HIGH_PERFORMANCE_CAPABILITIES = (Capability.THERMAL_MANAGEMENT,)


def default_test_profile() -> HardwareProfile:
    """Return a virtual test profile; it does not describe a physical board."""
    return HardwareProfile(
        profile_id="morph-software-test",
        name="MORPH Software Test Profile",
        profile_version="1.0",
        profile_kind="software_test",
        capabilities=frozenset(Capability),
    )


@dataclass
class MorphSystem:
    started: list[str] = field(default_factory=list)
    power: PowerManager = field(default_factory=PowerManager)
    failed_component: str | None = None
    boot_error: str | None = None
    hal: HardwareAbstractionLayer = field(
        default_factory=lambda: HardwareAbstractionLayer(default_test_profile())
    )

    def start(self, component: str) -> None:
        if self.power.state is not PowerState.BOOTING:
            raise RuntimeError("Cannot initialize components unless MORPH is booting")

        if component not in BOOT_ORDER:
            raise ValueError(f"Unknown component: {component}")

        expected_index = len(self.started)
        if expected_index >= len(BOOT_ORDER):
            raise RuntimeError("MORPH is already fully booted")

        expected = BOOT_ORDER[expected_index]
        if component != expected:
            raise RuntimeError(
                f"Cannot start {component}: expected {expected}"
            )

        self.started.append(component)
        print(f"[OK] {component} initialized")

    def boot(self) -> None:
        if self.power.state is not PowerState.OFF:
            raise RuntimeError("Cannot boot unless MORPH is off")

        self.started.clear()
        self.failed_component = None
        self.boot_error = None

        self.power.power_on()
        try:
            for capability in CRITICAL_CAPABILITIES:
                self.hal.require(capability)
            for component in BOOT_ORDER:
                self.start(component)
        except Exception as error:
            next_index = len(self.started)
            self.failed_component = (
                BOOT_ORDER[next_index]
                if next_index < len(BOOT_ORDER)
                else "hardware_profile"
            )
            if isinstance(error, UnsupportedCapabilityError):
                self.failed_component = "hardware_profile"
            self.boot_error = str(error)
            self.power.abort_boot()
            self.power.finish_shutdown()
            raise RuntimeError(
                f"Boot failed at {self.failed_component}: {error}"
            ) from error

        self.power.finish_boot()

    def sleep(self) -> None:
        self.power.sleep()

    def wake(self) -> None:
        self.power.wake()

    def shutdown(self) -> None:
        self.power.shutdown()
        self.power.finish_shutdown()
        self.started.clear()
        self.failed_component = None
        self.boot_error = None

    @property
    def ready(self) -> bool:
        return (
            tuple(self.started) == BOOT_ORDER
            and self.power.state is PowerState.ON
            and self.failed_component is None
            and not self.hal.missing_capabilities(CRITICAL_CAPABILITIES)
        )

    @property
    def interactive_ready(self) -> bool:
        """True only when the system is booted and input/display are available."""
        return (
            self.ready
            and not self.hal.missing_capabilities(INTERACTIVE_CAPABILITIES)
        )

    @property
    def high_performance_ready(self) -> bool:
        """True only when thermal management is declared by the profile."""
        return (
            self.ready
            and not self.hal.missing_capabilities(HIGH_PERFORMANCE_CAPABILITIES)
        )

    def diagnostics(self) -> dict:
        """Return a structured snapshot of software state and declared profile."""
        next_index = len(self.started)
        next_component = (
            BOOT_ORDER[next_index]
            if next_index < len(BOOT_ORDER)
            else None
        )
        profile = self.hal.describe()
        missing_critical = self.hal.missing_capabilities(CRITICAL_CAPABILITIES)
        missing_optional = self.hal.missing_capabilities(OPTIONAL_CAPABILITIES)
        missing_performance = self.hal.missing_capabilities(
            HIGH_PERFORMANCE_CAPABILITIES
        )

        return {
            "power_state": self.power.state.value,
            "initialized_components": list(self.started),
            "next_component": next_component,
            "failed_component": self.failed_component,
            "boot_error": self.boot_error,
            "hardware_profile": profile,
            "missing_critical_capabilities": list(missing_critical),
            "missing_optional_capabilities": list(missing_optional),
            "missing_performance_capabilities": list(missing_performance),
            "ready": self.ready,
            "interactive_ready": self.interactive_ready,
            "high_performance_ready": self.high_performance_ready,
        }

    def status_report(self) -> str:
        """Return a readable status report for logs and troubleshooting."""
        status = self.diagnostics()
        components = status["initialized_components"]
        component_list = ", ".join(components) if components else "none"
        next_component = status["next_component"] or "none"
        failed_component = status["failed_component"] or "none"
        profile = status["hardware_profile"]
        missing_critical = ", ".join(
            status["missing_critical_capabilities"]
        ) or "none"
        missing_optional = ", ".join(
            status["missing_optional_capabilities"]
        ) or "none"
        missing_performance = ", ".join(
            status["missing_performance_capabilities"]
        ) or "none"
        ready = "YES" if status["ready"] else "NO"
        interactive_ready = "YES" if status["interactive_ready"] else "NO"
        high_performance_ready = (
            "YES" if status["high_performance_ready"] else "NO"
        )

        return (
            "MORPH STATUS\n"
            f"Power: {status['power_state']}\n"
            f"Initialized: {component_list}\n"
            f"Next component: {next_component}\n"
            f"Failed component: {failed_component}\n"
            f"Boot error: {status['boot_error'] or 'none'}\n"
            f"Profile: {profile['profile_id']} "
            f"({profile['name']}, v{profile['profile_version']})\n"
            f"Declared capabilities: {', '.join(profile['capabilities']) or 'none'}\n"
            f"Missing critical capabilities: {missing_critical}\n"
            f"Missing optional capabilities: {missing_optional}\n"
            f"Missing performance capabilities: {missing_performance}\n"
            f"System ready: {ready}\n"
            f"Interactive ready: {interactive_ready}\n"
            f"High-performance ready: {high_performance_ready}"
        )


if __name__ == "__main__":
    morph = MorphSystem()
    print("MORPH software boot simulation")
    morph.boot()
    print(morph.status_report())

    morph.sleep()
    print("\n" + morph.status_report())
    morph.wake()
    print("\n" + morph.status_report())

    morph.shutdown()
    print("\n" + morph.status_report())

    morph.boot()
    print("\n" + morph.status_report())
