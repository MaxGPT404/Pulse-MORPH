#!/usr/bin/env python3
"""Генерация компактной витрины и подробной шкалы прогресса MORPH."""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "hardware" / "project-progress.json"
README = ROOT / "README.md"
REPORT = ROOT / "Прогресс проекта.md"
START = "<!-- MORPH_PROGRESS_START -->"
END = "<!-- MORPH_PROGRESS_END -->"
STATUS = {"completed": "Завершён", "in_progress": "В работе", "blocked": "Заблокирован", "not_started": "Не начат"}

def render(data):
    phases = data["phases"]
    if not phases or sum(p["weight"] for p in phases) != 100:
        raise ValueError("Сумма весов этапов должна быть равна 100.")
    for phase in phases:
        if phase["status"] not in STATUS or not 0 <= phase["completion"] <= 100 or phase["weight"] <= 0:
            raise ValueError("Некорректный этап: " + str(phase.get("id")))
    total = round(sum(p["weight"] * p["completion"] / 100 for p in phases))
    bar = "█" * round(total / 10) + "░" * (10 - round(total / 10))
    summary = (START + "\n**Общий прогресс: " + str(total) + "%**  " + bar + "\n\n"
        + "**Сейчас:** " + data["current_milestone"] + "  \n"
        + "**Следующая контрольная точка:** " + data["next_milestone"] + "  \n"
        + "[Подробная шкала и критерии](Прогресс%20проекта.md)\n" + END)
    lines = ["# Прогресс проекта Pulse MORPH", "", "**Дата оценки:** " + data["updated"] + "  ",
        "**Общий прогресс:** " + str(total) + "%  " + bar, "", data["method"], "",
        "> Это оценка зрелости подтверждённых результатов, а не процент написанного кода. Документы и симуляции не считаются физической реализацией.", "",
        "## Этапы", "", "| Этап | Вес | Готовность этапа | Вклад в общий прогресс | Статус |",
        "|---|---:|---:|---:|---|"]
    for p in phases:
        contribution = p["weight"] * p["completion"] / 100
        lines.append("| " + p["name"] + " | " + str(p["weight"]) + "% | " + str(p["completion"]) + "% | " + format(contribution, "g") + "% | " + STATUS[p["status"]] + " |")
    lines += ["", "## Контрольные точки", ""]
    for p in phases:
        lines += ["### " + p["name"], "", "**Текущий результат:** " + p["result"], "", "**Следующее действие:** " + p["next"], ""]
    lines += ["## Текущая работа", "", "**Текущая контрольная точка:** " + data["current_milestone"], "",
        "**Следующая контрольная точка:** " + data["next_milestone"], "", "## Блокировки", ""]
    lines += ["- " + b for b in data["blockers"]]
    lines += ["", "## Правила расчёта", ""] + ["- " + r for r in data["rules"]]
    lines += ["", "## Источник данных", "", "Единственный источник чисел и статусов: hardware/project-progress.json. README и этот документ формируются скриптом tools/update_progress.py.", ""]
    return summary, "\n".join(lines)

def main():
    data = json.loads(DATA.read_text(encoding="utf-8"))
    summary, report = render(data)
    readme = README.read_text(encoding="utf-8")
    if START in readme and END in readme:
        before, rest = readme.split(START, 1)
        _, after = rest.split(END, 1)
        readme = before + summary + after
    else:
        readme = readme.rstrip() + "\n\n" + summary + "\n"
    README.write_text(readme, encoding="utf-8")
    REPORT.write_text(report, encoding="utf-8")

if __name__ == "__main__":
    main()
