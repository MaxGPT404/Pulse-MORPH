"""Export the draft HID report descriptor for independent inspection."""

import sys
from pathlib import Path

from simulation.hid_report import HID_REPORT_DESCRIPTOR


def main() -> int:
    destination = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("/tmp/morph-gamepad-report-descriptor.bin")
    destination.write_bytes(HID_REPORT_DESCRIPTOR)
    print(f"Exported {len(HID_REPORT_DESCRIPTOR)} descriptor bytes to {destination}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
