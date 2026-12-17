import unittest

from simulation.power_manager import PowerManager, PowerState


class PowerManagerTests(unittest.TestCase):
    def test_starts_off(self):
        power = PowerManager()
        self.assertIs(power.state, PowerState.OFF)

    def test_normal_startup(self):
        power = PowerManager()
        power.power_on()
        self.assertIs(power.state, PowerState.BOOTING)

        power.finish_boot()
        self.assertIs(power.state, PowerState.ON)

    def test_sleep_and_wake(self):
        power = PowerManager()
        power.power_on()
        power.finish_boot()
        power.sleep()
        self.assertIs(power.state, PowerState.SLEEP)

        power.wake()
        self.assertIs(power.state, PowerState.ON)

    def test_shutdown_from_on(self):
        power = PowerManager()
        power.power_on()
        power.finish_boot()
        power.shutdown()
        self.assertIs(power.state, PowerState.SHUTTING_DOWN)

        power.finish_shutdown()
        self.assertIs(power.state, PowerState.OFF)

    def test_shutdown_from_sleep(self):
        power = PowerManager()
        power.power_on()
        power.finish_boot()
        power.sleep()
        power.shutdown()
        power.finish_shutdown()
        self.assertIs(power.state, PowerState.OFF)

    def test_failed_boot_can_be_aborted_safely(self):
        power = PowerManager()
        power.power_on()
        power.abort_boot()
        self.assertIs(power.state, PowerState.SHUTTING_DOWN)
        power.finish_shutdown()
        self.assertIs(power.state, PowerState.OFF)

    def test_cannot_wake_when_off(self):
        power = PowerManager()
        with self.assertRaisesRegex(RuntimeError, "expected sleep"):
            power.wake()

    def test_cannot_sleep_during_boot(self):
        power = PowerManager()
        power.power_on()
        with self.assertRaisesRegex(RuntimeError, "expected on"):
            power.sleep()

    def test_cannot_power_on_twice(self):
        power = PowerManager()
        power.power_on()
        with self.assertRaisesRegex(RuntimeError, "expected off"):
            power.power_on()

    def test_cannot_finish_boot_when_off(self):
        power = PowerManager()
        with self.assertRaisesRegex(RuntimeError, "expected booting"):
            power.finish_boot()

    def test_cannot_finish_shutdown_without_shutdown(self):
        power = PowerManager()
        with self.assertRaisesRegex(RuntimeError, "expected shutting_down"):
            power.finish_shutdown()

    def test_cannot_shutdown_during_boot(self):
        power = PowerManager()
        power.power_on()
        with self.assertRaisesRegex(RuntimeError, "Cannot shut down from booting"):
            power.shutdown()

    def test_cannot_abort_boot_when_on(self):
        power = PowerManager()
        power.power_on()
        power.finish_boot()
        with self.assertRaisesRegex(RuntimeError, "expected booting"):
            power.abort_boot()


if __name__ == "__main__":
    unittest.main()
