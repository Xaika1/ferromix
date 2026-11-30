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

Скрипт проверки нужен, когда программа не запускается, сразу закрывается, показывает чёрный экран, не открывает PDF/сайты или не пишет/не транслирует. Он собирает всё нужное для диагностики в один текстовый журнал.

### Что проверяется

1. Версия программы, дата сборки, коммит (если запуск из папки проекта).
2. Система: ОС, ядро/версия Windows, тип сессии (Wayland/X11), видеокарты, объём памяти.
3. GStreamer: версия и наличие нужных элементов — декодирование, кодировщики H.264/AAC, контейнеры MP4/MKV/FLV/TS, RTMP/SRT, захват экрана и камеры. В Windows — наличие DLL плагинов в папке программы.
4. Презентации: Poppler (`pdftoppm`, `pdfinfo`) для PDF, LibreOffice для PowerPoint/ODP, браузер для сайтов.
5. Файл настроек `settings.json` (ключи трансляций заменяются на `***`).
6. Запуск FerroMix с подробными логами (`GST_DEBUG=2`, `RUST_BACKTRACE=1`) и ожидание ответа веб-API (до 30 с).
7. После закрытия программы — код выхода и полный вывод программы.

### Linux

Из папки проекта:

```
./check-launch.sh            # запустить, проверить и оставить работать
./check-launch.sh --quick    # запустить, проверить и сразу закрыть
./check-launch.sh --bin ~/.local/bin/ferromix   # проверить установленную копию
```

Если собранного файла нет, скрипт сам выполнит `cargo build --release`. Таймаут ожидания API меняется переменной `FERROMIX_CHECK_TIMEOUT=60`, уровень логов GStreamer — `GST_DEBUG=3` (больше подробностей).

Журнал: `~/.local/state/ferromix/logs/launch-ДАТА_ВРЕМЯ.log` — путь выводится в конце.

### Windows

1. Откройте меню «Пуск» → папка FerroMix → «FerroMix Startprüfung (Protokoll)» / «FerroMix — проверка запуска (журнал)». В портативной версии — дважды щёлкните `FerroMix-check.cmd` в папке программы.
2. Откроется консоль с ходом проверки, затем окно FerroMix.
3. Повторите действие, при котором возникает проблема, и закройте FerroMix — журнал допишется, консоль покажет путь к нему.

Для автотеста из консоли: `powershell -ExecutionPolicy Bypass -File check-launch.ps1 -Quick` (параметры `-Timeout 60`, `-Exe путь\к\ferromix.exe`).

Журнал: `%LOCALAPPDATA%\FerroMix\logs\launch-ДАТА_ВРЕМЯ.log` (вставьте этот путь в адресную строку Проводника).

### Как читать результат

| Строка в журнале | Что значит | Что делать |
|---|---|---|
| `РЕЗУЛЬТАТ / ERGEBNIS: OK` | программа запустилась, веб-API отвечает | всё в порядке; если проблема в конкретной функции — смотрите раздел «Вывод программы» |
| `процесс работает, но веб-API не ответил` | окно открылось, но API выключен или все порты 8088–8097 заняты | включить «Веб-API» в Einstellungen → Optionen или освободить порт |
| `FAIL — процесс завершился при запуске` | программа упала сразу | смотреть последние строки «Вывод программы», код выхода; в Linux — `coredumpctl info` |
| `[--]` у элемента GStreamer | не хватает плагина | Linux: `sudo pacman -S gst-plugins-good gst-plugins-bad gst-plugins-ugly gst-libav`; Windows: переустановить FerroMix |
| `[--] pdftoppm` | PDF-презентации не будут работать | Linux: `sudo pacman -S poppler`; Windows: переустановить FerroMix (Poppler входит в сборку) |
| `[--] LibreOffice` | не откроются PowerPoint/ODP | установить LibreOffice или сохранить презентацию в PDF |
| `[--] браузер для сайтов` | сайты в презентации не покажутся | установить Chromium/Chrome/Edge/Firefox |

Для сообщения об ошибке приложите файл журнала целиком — в нём нет ключей трансляций, но есть пути к файлам и адреса потоков, просмотрите его перед отправкой.

## Веб-API

`http://localhost:8088/api/?Function=...` — функции в стиле vMix (Cut, Fade, AddInput, StartRecording и др.), веб-пульт на `http://localhost:8088/`.
