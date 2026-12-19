#!/usr/bin/env python3
"""Экспорт автономного проекта Wokwi из исходников UI Board MORPH."""

from __future__ import annotations

import argparse
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / "wokwi" / "ui_board_matrix"
OUTPUT = PROJECT / "browser"

def expected_files() -> dict[Path, str]:
    header = (PROJECT / "src" / "matrix_debouncer.h").read_text(encoding="utf-8")
    source = (PROJECT / "src" / "main.cpp").read_text(encoding="utf-8")
    diagram = (PROJECT / "diagram.json").read_text(encoding="utf-8")
    header = header.removeprefix("#pragma once").strip()
    include = '#include "matrix_debouncer.h"'
    if source.count(include) != 1:
        raise ValueError("Ожидалась ровно одна ссылка на matrix_debouncer.h")
    sketch = source.replace(include, header)
    return {
        OUTPUT / "sketch.ino": sketch,
        OUTPUT / "diagram.json": diagram,
    }

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="проверить актуальность экспорта")
    args = parser.parse_args()
    stale = []
    for path, content in expected_files().items():
        if args.check:
            if not path.is_file() or path.read_text(encoding="utf-8") != content:
                stale.append(path.relative_to(ROOT).as_posix())
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
            print(f"Обновлён: {path.relative_to(ROOT)}")
    if stale:
        print("Устаревшие файлы браузерного проекта: " + ", ".join(stale), file=sys.stderr)
        print("Запусти: python tools/export_wokwi_browser.py", file=sys.stderr)
        return 1
    if args.check:
        print("Браузерный проект Wokwi синхронизирован с исходниками.")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
