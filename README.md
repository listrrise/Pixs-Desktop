# Pixs Desktop

<img src="assets/pixs.png" alt="Pixs" width="100" align="right">

**Интерактивный AI-компаньон для Linux Wayland.**

Pixs Desktop объединяет анимированный настольный виджет и интерфейс взаимодействия с AI-ассистентом. Приложение отображает состояние выполняемых задач, реагирует на действия и позволяет управлять рабочим столом через ограниченный интерфейс SentinelX или локальную модель Ollama.

[![Build AppImage](https://github.com/listrrise/Pixs-Desktop/actions/workflows/appimage.yml/badge.svg)](https://github.com/listrrise/Pixs-Desktop/actions/workflows/appimage.yml)
![Version](https://img.shields.io/badge/version-1.4.0--preview-8957e5)
![Platform](https://img.shields.io/badge/platform-Linux%20%2F%20Wayland-1793d1)

[Скачать AppImage](https://github.com/listrrise/Pixs-Desktop/actions/runs/51815161596) · [Установка](#установка) · [Совместимость](#совместимость) · [Команды](#команды)

## Возможности

- Нативный 3D-рендерер на Rust и GTK3 с анимациями, мимикой и уведомлениями.
- Компактный прозрачный виджет, расширяющийся во время выполнения задач.
- Настраиваемый персонаж: три формы, пять цветов, наушники, ушки и антенна.
- Интеграция с ChatGPT через SentinelX: управление курсором, клавиатурой, прокруткой и захват экрана.
- Локальная интеграция с Ollama и автоматическое обнаружение установленных моделей.
- Графический мастер первичной настройки и тестовые анимации без реального ввода.
- Сохранение настроек и существующей регистрации при обновлении.

## Совместимость

| Среда | Статус | Механизм |
| --- | --- | --- |
| Hyprland (Wayland) | Основной режим | Hyprland IPC, wlrctl, wtype, grim |
| KDE Plasma (Wayland) | Экспериментальный режим | XDG RemoteDesktop / ScreenCast, PipeWire |
| X11 | Не поддерживается | — |

**Текущая версия — 1.4.0 Preview.** Rust и Python проходят автоматические тесты, AppImage успешно собран. Полноценное тестирование KDE на реальном рабочем столе ещё требуется.

На Hyprland текущая реализация рассчитана на один монитор HDMI-A-1, 1920×1080, масштаб 100%, без поворота, с координатами (0,0). В KDE поддерживается один монитор; координаты и изображение нормализуются к 1920×1080. При другом соотношении сторон изображение может быть искажено. Слежение за пользовательским курсором доступно только на Hyprland; ввод Unicode в KDE зависит от KWin.

## Установка

### Вариант 1. AppImage

1. Открыть [GitHub Actions](https://github.com/listrrise/Pixs-Desktop/actions/runs/51815161596) и скачать архив **Pixs-Desktop-x86_64** в разделе Artifacts (может потребоваться вход в GitHub).
2. Распаковать архив.
3. Сделать файл исполняемым и запустить:

   ```bash
   chmod +x Pixs-Desktop-1.4.0-x86_64.AppImage
   ./Pixs-Desktop-1.4.0-x86_64.AppImage
   ```

AppImage содержит приложение и готовый Rust-бинарник, но использует системные библиотеки GTK3, gtk-layer-shell, Python GI/Pillow и зависимости выбранной среды. Компилятор Rust для AppImage не требуется.

### Вариант 2. Сборка из исходников

```bash
git clone https://github.com/listrrise/Pixs-Desktop.git
cd Pixs-Desktop
./launch.sh
```

Для сборки необходимо предварительно установить зависимости.

### Системные зависимости

<details>
<summary><b>Arch Linux / Artix Linux — Hyprland</b></summary>

```bash
sudo pacman -S --needed rust pkgconf gtk3 gtk-layer-shell python python-pillow python-gobject python-cairo git grim wlrctl wtype
```

</details>

<details>
<summary><b>Arch Linux / Artix Linux — KDE Plasma</b></summary>

```bash
sudo pacman -S --needed rust pkgconf gtk3 gtk-layer-shell python python-pillow python-gobject python-cairo git gstreamer gst-plugins-base gst-plugins-good gst-plugin-pipewire pipewire wireplumber xdg-desktop-portal xdg-desktop-portal-kde
```

Для Artix поддержка не требует systemd. PipeWire и WirePlumber должны работать в текущем сеансе; не требуется запускать их повторно, если они уже активны.

</details>

<details>
<summary><b>Debian / Ubuntu — KDE Plasma</b></summary>

```bash
sudo apt install cargo rustc pkg-config libgtk-3-dev libgtk-layer-shell-dev libcairo2-dev libpango1.0-dev libgdk-pixbuf-2.0-dev python3 python3-venv python3-pil python3-gi python3-gi-cairo git gir1.2-gtk-3.0 gir1.2-gstreamer-1.0 gir1.2-gst-plugins-base-1.0 gstreamer1.0-pipewire gstreamer1.0-plugins-base pipewire wireplumber xdg-desktop-portal xdg-desktop-portal-kde
```

Названия пакетов могут различаться в зависимости от версии дистрибутива.

</details>

Необходимо запускать Pixs от обычного пользователя, без sudo. Установщик размещает компоненты в `~/.local/share/pixs-desktop` и создаёт команду `~/.local/bin/pixs`.

## Первичная настройка

При первом запуске открывается графический мастер. Для KDE необходимо выбрать сессию **Plasma (Wayland)**. Проверить тип текущей сессии можно командой:

```bash
echo $XDG_SESSION_TYPE
```

### ChatGPT / SentinelX

1. Выбрать режим ChatGPT в мастере.
2. Настроить внешность персонажа.
3. Подключить приложение SentinelX в ChatGPT и открыть страницу привязки устройства.
4. Ввести код привязки в защищённое поле мастера и дождаться установки ограниченного агента.
5. В KDE подтвердить системное разрешение на захват экрана и управление мышью и клавиатурой.

Для регистрации требуется подключение к интернету. Используется официальный исходный репозиторий SentinelX; необходимо доверять этому провайдеру. Код привязки не следует передавать третьим лицам.

### Локальная модель / Ollama

1. Установить [Ollama](https://ollama.com/download/linux) и загрузить подходящую модель.
2. Запустить локальный сервер по адресу `127.0.0.1:11434`.
3. Выбрать локальное подключение и модель в мастере Pixs.

Локальный чат предлагает одну операцию за запрос, которая требует явного подтверждения. Снимок экрана передаётся модели только при включённом разрешении и поддержке изображений. Полноценное автономное многошаговое выполнение задач пока не реализовано.

## Использование

Нажатие на виджет в состоянии покоя открывает настройки: внешность, аксессуары, скорость анимаций, уведомления, слежение за курсором и тестовые действия.

Уведомления автоматически скрываются через пять секунд. Завершение группы операций определяется по периоду бездействия.

## Команды

| Команда | Назначение |
| --- | --- |
| `pixs` | Запуск с сохранённой конфигурацией или мастер первого запуска |
| `pixs wizard` | Повторная настройка подключения |
| `pixs start` | Запуск настроенного SentinelX |
| `pixs stop` | Завершение сеанса управления |
| `pixs customize` | Настройка внешности для следующего запуска |
| `pixs settings` | Настройки активного виджета |
| `pixs preview` | Тестовое уведомление |
| `pixs animate click` | Демонстрация анимации клика без ввода |
| `pixs settings-demo` | Демонстрация настроек без подключения (1920×1080) |
| `pixs test` | Локальные тесты (требуется Rust toolchain) |

## Обновление

Завершить текущую сессию, обновить исходники и повторно выполнить установщик:

```bash
pixs stop
git pull
./launch.sh
```

Существующая регистрация SentinelX сохраняется. Путь ограниченного API обновляется с резервной копией конфигурации. Не следует запускать Pixs одновременно с прежним мостом `ai_cursor_all.py`.

## Безопасность

- Доступ к управлению предоставляется только на время активной сессии. Сессия завершается при отзыве разрешения, остановке процесса, команде `pixs stop` или по истечении срока действия (120 минут по умолчанию).
- Прозрачный ARGB-слой не перехватывает ввод за пределами виджета и настроек.
- Интерфейс SentinelX ограничен операциями управления рабочим столом и не предоставляет произвольного выполнения shell-команд.
- Снимки экрана запрашиваются по команде и не записываются в файлы. В KDE также используются два локальных кадра для проверки прозрачности перед открытием сессии.
- Настройки внешности и режима подключения хранятся в `~/.config/pixs-desktop/`. Не следует публиковать регистрационные файлы SentinelX, в том числе `identity.json`.

## Разработка

| Компонент | Технологии |
| --- | --- |
| Настольный виджет | Rust, GTK3, Cairo, gtk-layer-shell |
| Мастер настройки и UI API | Python, GTK3 |
| Управление Wayland | Hyprland IPC или XDG Desktop Portal |
| AI-интеграция | SentinelX / Ollama |
| Сборка | Cargo, Bash, AppImage, GitHub Actions |

Проверка исходников:

```bash
cargo test --locked --offline
python3 bridge.py --self-test
```

Для самостоятельной сборки AppImage необходимо установить официальный [appimagetool](https://github.com/AppImage/appimagetool/releases), затем выполнить:

```bash
./build-appimage.sh
```

Автоматические сборки доступны в разделе [Actions](https://github.com/listrrise/Pixs-Desktop/actions/workflows/appimage.yml).

## Обратная связь

Сообщения об ошибках и предложения по развитию принимаются в разделе [Issues](https://github.com/listrrise/Pixs-Desktop/issues). В отчёте желательно указать дистрибутив, окружение рабочего стола, тип сессии, версию Pixs и диагностическое сообщение, не включая регистрационные коды или приватные данные.

[Документация предыдущей версии 1.3.0](README-hyprland-1.3.md)
