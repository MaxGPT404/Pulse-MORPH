"""Расчётная модель энергопотребления MORPH.

Параметры компонентов и коэффициенты не задаются автоматически.
Функции агрегирования принимают только измеренные или явно помеченные
пользователем значения.
"""

import math


def _positive(value, name):
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"{name} должна быть числом")
    if not math.isfinite(value) or value <= 0:
        raise ValueError(f"{name} должна быть конечной и положительной")


def _unit_interval(value, name, allow_zero=True):
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"{name} должна быть числом")
    lower_ok = value >= 0 if allow_zero else value > 0
    if not math.isfinite(value) or not lower_ok or value > 1:
        left = "от 0" if allow_zero else "больше 0"
        raise ValueError(f"{name} должна быть {left} и не больше 1")


def required_load_energy(power_w, duration_h):
    """Энергия, которую должны получить нагрузки, в Вт·ч."""
    _positive(power_w, "Мощность")
    _positive(duration_h, "Время")
    return power_w * duration_h


def required_nominal_battery_energy(power_w, duration_h, path_efficiency,
                                    usable_energy_fraction):
    """Номинальная энергия сборки при заданных КПД и доле использования."""
    _unit_interval(path_efficiency, "КПД силового тракта", allow_zero=False)
    _unit_interval(usable_energy_fraction, "Доля используемой энергии",
                   allow_zero=False)
    return required_load_energy(power_w, duration_h) / (
        path_efficiency * usable_energy_fraction
    )


def runtime_hours(nominal_battery_wh, path_efficiency,
                  usable_energy_fraction, average_load_w):
    """Расчётная автономность в часах при заданных исходных параметрах."""
    _positive(nominal_battery_wh, "Энергия батареи")
    _positive(average_load_w, "Мощность нагрузки")
    _unit_interval(path_efficiency, "КПД силового тракта", allow_zero=False)
    _unit_interval(usable_energy_fraction, "Доля используемой энергии",
                   allow_zero=False)
    return (
        nominal_battery_wh * path_efficiency * usable_energy_fraction
        / average_load_w
    )


def aggregate_load_profile(subsystems):
    """Агрегирует профиль нагрузки по состояниям подсистем.

    Формат каждой подсистемы:
    {"id": "compute", "states": [
        {"power_w": 4.2, "duty_fraction": 0.7},
        {"power_w": 1.1, "duty_fraction": 0.2},
    ]}

    Доли времени одной подсистемы не должны превышать 1. Остаток
    трактуется как выключенное состояние с нулевым потреблением.
    Средняя мощность — сумма взвешенных состояний. Пиковая мощность —
    консервативная верхняя оценка: сумма максимума каждой подсистемы,
    как если бы все максимумы совпали по времени.
    """
    if not isinstance(subsystems, list) or not subsystems:
        raise ValueError("Нужен непустой список подсистем")

    seen_ids = set()
    average_total = 0.0
    peak_upper_bound = 0.0

    for subsystem in subsystems:
        if not isinstance(subsystem, dict):
            raise ValueError("Описание подсистемы должно быть объектом")
        subsystem_id = subsystem.get("id")
        if not isinstance(subsystem_id, str) or not subsystem_id.strip():
            raise ValueError("У подсистемы должен быть непустой id")
        if subsystem_id in seen_ids:
            raise ValueError(f"Повторный id подсистемы: {subsystem_id}")
        seen_ids.add(subsystem_id)

        states = subsystem.get("states")
        if not isinstance(states, list) or not states:
            raise ValueError(f"У {subsystem_id} отсутствуют состояния")

        duty_total = 0.0
        state_peak = 0.0
        for state in states:
            if not isinstance(state, dict):
                raise ValueError("Описание состояния должно быть объектом")
            power = state.get("power_w")
            duty = state.get("duty_fraction")
            if isinstance(power, bool) or not isinstance(power, (int, float)):
                raise ValueError("Мощность состояния должна быть числом")
            if not math.isfinite(power) or power < 0:
                raise ValueError("Мощность состояния должна быть конечной и неотрицательной")
            _unit_interval(duty, "Доля времени")
            duty_total += duty
            if duty_total > 1 + 1e-12:
                raise ValueError(f"Сумма долей времени {subsystem_id} превышает 1")
            average_total += power * duty
            if duty > 0:
                state_peak = max(state_peak, power)

        peak_upper_bound += state_peak

    return {
        "average_power_w": average_total,
        "conservative_peak_upper_bound_w": peak_upper_bound,
    }
