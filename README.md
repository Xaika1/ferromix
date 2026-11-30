# FerroMix

Учебная студия видеомикширования и трансляций в стиле vMix, написанная на Rust (egui + GStreamer). Linux и Windows.

Подробности о функциях и проверке — в файле «Состояние проекта.docx».

## Язык / Sprache

Интерфейс на немецком (по умолчанию) и русском. Переключение: меню «🌐 Sprache / Язык» или «Einstellungen → Optionen». Выбор сохраняется в настройках.

Die Oberfläche ist auf Deutsch (Standard) und Russisch verfügbar. Umschalten über das Menü „🌐 Sprache / Язык“ oder „Einstellungen → Optionen“.

## Презентации и сайты

Вход «📑 Präsentation / Webseiten» показывает слайды из:

- PDF (страницы рендерит Poppler: `pdftoppm`/`pdfinfo`; в Windows-сборку он уже встроен);
- PowerPoint / ODP / Word / Excel (конвертируются через LibreOffice, если он установлен);
- изображений и папок с изображениями;
- сайтов (снимок страницы через Chromium/Chrome/Edge или Firefox в фоновом режиме; можно задать высоту страницы для прокрутки и автообновление).

Листание: кнопки ⏮ ◀ ▶ ⏭ под предпросмотром/выходом, клавиши →/PageDown, ←/PageUp, ↑/↓ — прокрутка страницы, автосмена по таймеру. API: `NextItem`, `PreviousItem`, `SelectIndex&Value=N`, `LastItem`, `ScrollUp`, `ScrollDown`, `SetScroll&Value=0..100`; добавление: `AddInput&Value=Presentation|файл.pdf|https://сайт`.

## Сборка под Linux

Нужны Rust (rustup) и GStreamer с плагинами good/bad/ugly и libav.

```
./install-linux.sh   # сборка + ярлык в меню приложений
./ferromix.sh        # запуск из папки проекта (пересобирает при изменениях)
```

## Сборка под Windows (кросс-компиляция в Docker)

```
./build-windows.sh gstreamer-1.0-mingw-x86_64-1.28.8.exe
```

Результат в `target/wincross/dist/`:

- `FerroMix-<версия>-Setup-x64.exe` — установщик (ставит в профиль пользователя без прав администратора, ярлыки в «Пуск» и на рабочем столе, удаление через «Приложения»);
- `FerroMix-windows-x64.zip` — портативная версия, запуск `FerroMix.cmd`.

## Проверка запуска с журналом

Если программа не запускается или ведёт себя странно — запустите проверку, она соберёт сведения о системе, плагинах GStreamer, Poppler/LibreOffice/браузере, настройках (ключи трансляций скрыты), запустит FerroMix с `GST_DEBUG=2`, проверит ответ веб-API и сохранит весь вывод программы в журнал.

- Linux: `./check-launch.sh` (или `./check-launch.sh --quick` — проверить и сразу закрыть). Журналы: `~/.local/state/ferromix/logs/`.
- Windows: `FerroMix-check.cmd` в папке программы или ярлык «FerroMix Startprüfung» в меню «Пуск». Журналы: `%LOCALAPPDATA%\FerroMix\logs\`.

## Веб-API

`http://localhost:8088/api/?Function=...` — функции в стиле vMix (Cut, Fade, AddInput, StartRecording и др.), веб-пульт на `http://localhost:8088/`.
