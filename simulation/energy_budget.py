"""Расчётная модель энергопотребления MORPH без выдуманных параметров компонентов.

Все коэффициенты преобразования и доступной энергии задаются вызывающей стороной:
они зависят от выбранной силовой архитектуры и аккумуляторных ячеек.
"""


def required_load_energy(power_w, duration_h):
    """Энергия, которую должны получить нагрузки, в Вт·ч."""
    if power_w <= 0:
        raise ValueError("Мощность должна быть положительной")
    if duration_h <= 0:
        raise ValueError("Время должно быть положительным")
    return power_w * duration_h


def required_nominal_battery_energy(power_w, duration_h, path_efficiency,
                                    usable_energy_fraction):
    """Оценка номинальной энергии сборки при явно заданных коэффициентах.

    path_efficiency — доля энергии, дошедшая от батареи до нагрузок.
    usable_energy_fraction — доля номинальной энергии, разрешённая к
    использованию в заданных условиях. Оба значения должны быть в (0, 1].
    """
    for name, value in (
        ("КПД силового тракта", path_efficiency),
        ("Доля используемой энергии", usable_energy_fraction),
    ):
        if not 0 < value <= 1:
            raise ValueError(f"{name} должна быть больше 0 и не больше 1")
    return required_load_energy(power_w, duration_h) / (
        path_efficiency * usable_energy_fraction
    )


def runtime_hours(nominal_battery_wh, path_efficiency,
                  usable_energy_fraction, average_load_w):
    """Расчётная автономность в часах при заданных исходных параметрах."""
    if nominal_battery_wh <= 0:
        raise ValueError("Энергия батареи должна быть положительной")
    if average_load_w <= 0:
        raise ValueError("Мощность нагрузки должна быть положительной")
    for name, value in (
        ("КПД силового тракта", path_efficiency),
        ("Доля используемой энергии", usable_energy_fraction),
    ):
        if not 0 < value <= 1:
            raise ValueError(f"{name} должна быть больше 0 и не больше 1")
    return (
        nominal_battery_wh * path_efficiency * usable_energy_fraction
        / average_load_w
    )
