# Выбор GUI toolkit для MORPH

**Версия:** 0.1  
**Дата:** 18 декабря 2026 года  
**Статус:** предварительное техническое сравнение; окончательный выбор не утверждён.

## 1. Требования MORPH

GUI toolkit должен:
- поддерживать Linux ARM64 и целевую сборку на Buildroot;
- иметь удобный Rust API, поскольку Rust рассматривается для системной логики;
- работать с аппаратным GPU-ускорением;
- поддерживать Wayland для оконного Computer Mode;
- позволять полноэкранный Console/Game Mode;
- работать с физическим вводом, touch и динамической ориентацией;
- обеспечивать кастомный интерфейс, анимации и адаптивную компоновку;
- не привязывать общую логику MORPH к одному графическому серверу.

## 2. Сравнение

| Критерий | Slint | Qt Quick | GTK 4 |
|---|---|---|---|
| Rust | Официальный Rust API | Rust bindings доступны отдельно от основного Qt API | Rust bindings через gtk-rs |
| Embedded Linux | Поддерживается; в документации описан Buildroot | Зрелая embedded Linux-платформа | Работает на Wayland; embedded-компоновку нужно отдельно проверять |
| Wayland | Winit backend | Qt Wayland platform plugin | GDK Wayland backend |
| Прямой KMS/DRM | Есть LinuxKMS backend без Wayland/X11 | EGLFS/KMS варианты в зависимости от сборки | Не рассматриваем как основной direct-KMS путь |
| GPU | FemtoVG/OpenGL, WGPU/Vulkan; LinuxKMS OpenGL/Vulkan | Qt Quick использует ускоренный графический стек при корректном драйвере | Зависит от GTK/GSK backend и драйверов |
| Простой kiosk/fullscreen | LinuxKMS подходит для single-screen сценария | EGLFS подходит для fullscreen embedded | Обычно предполагается графическая среда |
| Оконный Computer Mode | Через Wayland compositor и Winit | Через Wayland compositor | Через Wayland compositor |
| Интеграция с Rust | Наиболее прямой путь из рассматриваемых | Возможно, но основной API и tooling ориентированы на C++/QML | Хорошая Rust-интеграция через gtk-rs |
| Лицензирование | GPLv3, индивидуальные/коммерческие варианты; условия embedded нужно проверять | LGPL/GPL для разных модулей или коммерческая лицензия | LGPL для GTK, лицензии отдельных зависимостей нужно учитывать |

## 3. Slint: технически наиболее подходящий кандидат

Официальная документация Slint подтверждает:
- поддержку Embedded Linux и успешное применение с Buildroot;
- работу при наличии OpenGL ES 2.0+ или Vulkan-драйвера;
- Winit backend с Wayland/X11 и несколькими renderer-вариантами;
- отдельный LinuxKMS backend, который работает напрямую через KMS/DRM без Wayland или X11;
- возможность использовать Wayland/X11 для нескольких приложений, а LinuxKMS — для single-screen приложений.

Важное ограничение: Slint Qt backend на текущей странице документации обозначен как software-only. Если потребуется GPU-ускорение, не следует выбирать его только ради интеграции с Qt. Для MORPH нужно тестировать Winit + FemtoVG/OpenGL либо Winit + WGPU/Vulkan, а также LinuxKMS как отдельный вариант.

## 4. Qt Quick: сильная альтернатива

Qt Quick имеет зрелую embedded Linux-интеграцию:
- EGLFS может работать без отдельного Wayland compositor;
- Qt Wayland подключается к compositor для оконной среды;
- аппаратное ускорение требует корректной связки kernel driver, EGL/GBM и userspace;
- Qt Widgets не следует путать с Qt Quick: для сложного анимированного интерфейса Qt рекомендует Qt Quick.

Минусы для текущего проекта:
- основной путь разработки Qt Quick ориентирован на C++ и QML, а Rust-интеграция будет отдельным слоем;
- у Qt есть лицензионные различия между LGPL, GPL и коммерческими модулями; конкретный состав нужно проверять перед распространением устройства или бинарников.

## 5. GTK 4

GTK 4 умеет работать с Wayland и имеет Rust bindings. Но для MORPH пока нет подтверждённого преимущества перед Slint или Qt Quick в сценарии embedded handheld с кастомной полноэкранной оболочкой и тесной Rust-интеграцией. Оставляем его резервным кандидатом, а не тратим ресурсы на параллельный прототип.

## 6. Предварительная архитектурная рекомендация

**Основной кандидат: Slint + Rust.**

Предлагаемая схема для проверки:
1. Wayland compositor остаётся общей графической средой Linux.
2. Slint использует Winit backend в Wayland-сессии.
3. Console/Game Mode запускает MORPH UI в полноэкранном режиме.
4. Computer Mode использует тот же compositor и отдельную оконную компоновку, не перезапуская ядро или графическую сессию.
5. LinuxKMS backend сохраняется как вариант для минимального single-screen/recovery режима, если отдельный compositor не нужен.

Это пока не финальное решение. Прямой LinuxKMS и полноценный оконный Wayland — разные режимы графической архитектуры; нельзя считать их одним и тем же backend с переключателем.

## 7. Что блокирует окончательный выбор

- Проверка графического стека на точном Radxa CM5 SKU и конкретном Linux-образе.
- Фактический драйвер Mali: Panthor/Panfrost или proprietary.
- Наличие рабочего OpenGL ES/Vulkan, GBM и Wayland на выбранном образе.
- Сборка выбранного Slint backend в Buildroot.
- Проверка работы compositor, fullscreen UI и оконных приложений.
- Измерение памяти, времени запуска, частоты кадров, input latency и энергопотребления.
- Долгосрочная модель распространения и лицензирования MORPH.

## 8. План проверки

1. Создать минимальное Slint-приложение на Rust для Linux x86_64 и проверить сборку.
2. Добавить два экрана/состояния Console/Game и Computer и переключение без перезапуска процесса.
3. Проверить ввод с клавиатуры и мыши на host-системе.
4. Проверить Winit + Wayland на обычном Linux.
5. После выбора Compute Module проверить тот же прототип на официальном Linux-образе производителя.
6. Сравнить OpenGL/Vulkan renderer и LinuxKMS только по фактической поддержке драйвера.
7. После успешного аппаратного теста перенести зависимости в Buildroot.

## 9. Источники

- Slint Embedded Linux: https://docs.slint.dev/latest/docs/slint/guide/platforms/embedded/
- Slint backends and renderers: https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
- Slint LinuxKMS: https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_linuxkms/
- Slint Winit: https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_winit/
- Slint pricing and licenses: https://slint.dev/pricing
- Qt Embedded Linux: https://doc.qt.io/qt-6/embedded-linux.html
- Qt embedded device configuration: https://doc.qt.io/qt-6/configure-linux-device.html
- Qt licensing: https://doc.qt.io/qt-6/licensing.html
- GTK 4 Wayland: https://docs.gtk.org/gtk4/wayland.html

## 10. Статус

- [x] Сопоставлены Slint, Qt Quick и GTK 4 по требованиям MORPH.
- [x] Подтверждена официальная поддержка Slint Embedded Linux и Buildroot.
- [x] Разделены direct KMS и оконная Wayland-архитектура.
- [x] Выделен предварительный кандидат Slint + Rust + Wayland/Winit.
- [ ] Создать host-прототип и проверить сборку.
- [ ] Проверить Wayland и GPU backend на реальном Compute Module.
- [ ] Выбрать окончательную графическую архитектуру после испытаний.

**Вывод:** Slint остаётся наиболее подходящим первым кандидатом для прототипа MORPH. Окончательный выбор откладывается до host-сборки, проверки Wayland/GPU и испытаний на выбранной вычислительной платформе.

## 11. Host-прототип Slint

Создан отдельный Rust-проект `ui/slint/` на Slint 1.19.1. UI содержит два логических режима и callback для переключения; Rust-код меняет состояние без перезапуска процесса. Версия прямой зависимости Slint и slint-build закреплена одинаково.

Отдельный workflow `.github/workflows/morph-slint-prototype.yml` выполняет `cargo check` и release-сборку на Linux host. Проверка не требует выбранного ARM Compute Module, но также не подтверждает работу на ARM64, Wayland compositor или Mali GPU.

**Лицензионный вопрос:** условия Slint различаются для GPLv3, индивидуального использования и коммерческого embedded-распространения. Текущая pricing-страница показывает отдельные лимиты и условия для embedded. До выпуска устройства нужно определить юридическую модель MORPH и повторно проверить актуальную лицензию; текущий host-прототип не фиксирует её.
