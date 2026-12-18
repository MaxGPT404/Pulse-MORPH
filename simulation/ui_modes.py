"""High-level MORPH UI mode model; it does not launch a graphical shell."""

from dataclasses import dataclass
from enum import Enum

from simulation.morph_boot import MorphSystem


class UIMode(Enum):
    CONSOLE_GAME = "console_game"
    COMPUTER = "computer"


@dataclass
class UIModeController:
    """Switches logical UI modes without restarting the MORPH system."""

    system: MorphSystem
    current_mode: UIMode | None = None

    def __post_init__(self) -> None:
        if not isinstance(self.system, MorphSystem):
            raise TypeError("UI mode controller requires a MorphSystem")
        if self.current_mode is not None and not isinstance(self.current_mode, UIMode):
            raise TypeError("Current mode must be a UIMode value or None")

    @property
    def can_switch(self) -> bool:
        return self.system.interactive_ready

    def set_mode(self, mode: UIMode) -> bool:
        """Set a mode; return False when the requested mode is already active."""
        if not isinstance(mode, UIMode):
            raise TypeError("Mode must be a UIMode value")
        if not self.can_switch:
            raise RuntimeError("UI modes require an interactive-ready system")
        if self.current_mode is mode:
            return False
        self.current_mode = mode
        return True

    def switch_mode(self) -> UIMode:
        """Toggle between Console/Game and Computer modes."""
        if self.current_mode is None:
            raise RuntimeError("No UI mode is active")
        target = (
            UIMode.COMPUTER
            if self.current_mode is UIMode.CONSOLE_GAME
            else UIMode.CONSOLE_GAME
        )
        self.set_mode(target)
        return target

    def diagnostics(self) -> dict[str, object]:
        return {
            "current_mode": (
                self.current_mode.value if self.current_mode is not None else None
            ),
            "can_switch": self.can_switch,
            "system_ready": self.system.ready,
            "interactive_ready": self.system.interactive_ready,
        }
