"""Software model of MORPH power-state management.

This models state transitions only; it does not control physical hardware.
"""

from enum import Enum


class PowerState(Enum):
    OFF = "off"
    BOOTING = "booting"
    ON = "on"
    SLEEP = "sleep"
    SHUTTING_DOWN = "shutting_down"


class PowerManager:
    def __init__(self) -> None:
        self.state = PowerState.OFF

    def power_on(self) -> None:
        self._transition(PowerState.OFF, PowerState.BOOTING)

    def finish_boot(self) -> None:
        self._transition(PowerState.BOOTING, PowerState.ON)

    def abort_boot(self) -> None:
        """Move a failed startup into the shutdown sequence."""
        self._transition(PowerState.BOOTING, PowerState.SHUTTING_DOWN)

    def sleep(self) -> None:
        self._transition(PowerState.ON, PowerState.SLEEP)

    def wake(self) -> None:
        self._transition(PowerState.SLEEP, PowerState.ON)

    def shutdown(self) -> None:
        if self.state not in (PowerState.ON, PowerState.SLEEP):
            raise RuntimeError(
                f"Cannot shut down from {self.state.value}"
            )
        self.state = PowerState.SHUTTING_DOWN

    def finish_shutdown(self) -> None:
        self._transition(PowerState.SHUTTING_DOWN, PowerState.OFF)

    def _transition(
        self,
        expected: PowerState,
        target: PowerState,
    ) -> None:
        if self.state is not expected:
            raise RuntimeError(
                f"Cannot transition from {self.state.value}; "
                f"expected {expected.value}"
            )
        self.state = target
        print(f"[POWER] {expected.value} -> {target.value}")
