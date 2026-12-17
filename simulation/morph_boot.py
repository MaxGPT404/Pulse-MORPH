"""Minimal executable model of the MORPH boot and power controls.

This is a software-side prototype, not a hardware emulator.
"""

from dataclasses import dataclass, field

from simulation.power_manager import PowerManager, PowerState


BOOT_ORDER = (
    "power",
    "compute",
    "kernel",
    "peripherals",
    "pulse_ui",
)


@dataclass
class MorphSystem:
    started: list[str] = field(default_factory=list)
    power: PowerManager = field(default_factory=PowerManager)

    def start(self, component: str) -> None:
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

        # A previous shutdown leaves the old boot sequence in the log.
        # Clear it so the next startup begins from the first component.
        self.started.clear()

        self.power.power_on()
        for component in BOOT_ORDER:
            self.start(component)
        self.power.finish_boot()

    def sleep(self) -> None:
        self.power.sleep()

    def wake(self) -> None:
        self.power.wake()

    def shutdown(self) -> None:
        self.power.shutdown()
        self.power.finish_shutdown()

    @property
    def ready(self) -> bool:
        return (
            tuple(self.started) == BOOT_ORDER
            and self.power.state is PowerState.ON
        )

    def diagnostics(self) -> dict:
        """Return a structured snapshot of the current software state."""
        next_index = len(self.started)
        next_component = (
            BOOT_ORDER[next_index]
            if next_index < len(BOOT_ORDER)
            else None
        )

        return {
            "power_state": self.power.state.value,
            "initialized_components": list(self.started),
            "next_component": next_component,
            "ready": self.ready,
        }

    def status_report(self) -> str:
        """Return a readable status report for logs and troubleshooting."""
        status = self.diagnostics()
        components = status["initialized_components"]
        component_list = ", ".join(components) if components else "none"
        next_component = status["next_component"] or "none"
        ready = "YES" if status["ready"] else "NO"

        return (
            "MORPH STATUS\n"
            f"Power: {status['power_state']}\n"
            f"Initialized: {component_list}\n"
            f"Next component: {next_component}\n"
            f"Ready: {ready}"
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
