"""Minimal executable model of the MORPH boot sequence.

This is a software-side prototype, not a hardware emulator.
"""

from dataclasses import dataclass, field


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
        for component in BOOT_ORDER:
            self.start(component)

    @property
    def ready(self) -> bool:
        return tuple(self.started) == BOOT_ORDER


if __name__ == "__main__":
    morph = MorphSystem()
    print("MORPH software boot simulation")
    morph.boot()
    print("SYSTEM READY" if morph.ready else "SYSTEM NOT READY")
