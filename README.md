# FerroMix

Учебная студия видеомикширования и трансляций в стиле vMix, написанная на Rust (egui + GStreamer). Основная платформа — **Windows 10/11 x64**, также работает в Linux.

Подробности о функциях и проверке — в файле «Состояние проекта.docx».

## Установка на Windows

Скачайте последнюю версию со страницы [Releases](https://github.com/Xaika1/ferromix/releases/latest) (там же — APK мобильного пульта):

- **`FerroMix-<версия>-Setup-x64.exe`** — установщик. Права администратора не нужны: программа ставится в `%LOCALAPPDATA%\Programs\FerroMix`, создаются ярлыки в «Пуске» и на рабочем столе, удаление — через «Параметры → Приложения». Язык установщика (Deutsch/English/Русский) выбирается при запуске.
- **`FerroMix-<версия>-windows-x64.zip`** — портативная версия: распакуйте в любую папку и запустите `FerroMix.cmd`.
- **`FerroMix-install-deps.cmd`** — установка всего нужного для работы одной командой (см. ниже).

GStreamer и Poppler (для PDF) уже входят в сборку, ничего дополнительно ставить не нужно. Для презентаций PowerPoint используется установленный Microsoft PowerPoint; если его нет — бесплатный LibreOffice (libreoffice.org).

### Автообновление

При запуске FerroMix проверяет на GitHub, не вышла ли новая версия. Если вышла — сверху появляется полоса «Доступна новая версия»:

- **Обновить** — установщик скачивается, проверяется (размер и SHA-256 из релиза), FerroMix закрывается, обновление ставится без мастера и программа запускается снова. Настройки и проекты сохраняются. Кнопка недоступна, пока идёт запись или трансляция.
- **Что нового** — страница релиза; **Позже** — скрыть до следующего запуска.

В портативной версии и в Linux вместо «Обновить» — кнопка «Скачать» (страница релиза). Проверку можно выключить в «Настройки → Параметры → Обновления», там же — «Проверить сейчас»; ещё — «Справка → Проверить обновления». Через API: `/api/?Function=CheckUpdate` и состояние `/api/update`. Обновление предлагается, только если номер версии в релизе больше установленного.

### Установка компонентов одной командой

`FerroMix-install-deps.cmd` можно скачать из релиза отдельно и запустить двойным щелчком — или открыть в «Пуске» → FerroMix → «FerroMix — установка компонентов» (он же лежит в папке программы). Скрипт:

1. Если FerroMix не установлен или вышла новая версия — скачивает установщик с GitHub и ставит его без вопросов мастера.
2. Проверяет, что GStreamer и Poppler в папке программы на месте.
3. Ставит Microsoft Visual C++ Runtime x64, если его нет.
4. Если нет ни Microsoft PowerPoint, ни LibreOffice — предлагает установить LibreOffice (для презентаций PowerPoint).
5. Если не найден ни один браузер — предлагает Microsoft Edge (для входов-сайтов).
6. Показывает видеокарты и дату драйверов; для Intel предлагает Intel Driver & Support Assistant (старый драйвер — частая причина падения при запуске), для NVIDIA/AMD со старым драйвером — даёт ссылку.
7. Предлагает разрешить FerroMix в брандмауэре для частной сети (пульт на телефоне, веб-пульт; спросит права администратора).

Программы ставятся через `winget`; если его нет — Visual C++ скачивается напрямую с Microsoft, для остального выводится ссылка. Перед каждой установкой скрипт спрашивает подтверждение. Параметры: `-Yes` — соглашаться со всем, `-CheckOnly` — только проверить, ничего не ставить, `-NoApp` — не устанавливать и не обновлять сам FerroMix. Журнал: `%LOCALAPPDATA%\FerroMix\logs\install-deps-ДАТА_ВРЕМЯ.log`.

Если Windows SmartScreen предупреждает о неизвестном издателе — «Подробнее» → «Выполнить в любом случае» (сборка не подписана сертификатом).

Настройки хранятся в `%APPDATA%\ferromix\settings.json`, журналы проверки — в `%LOCALAPPDATA%\FerroMix\logs\`.

## Языки / Sprachen / Languages

Интерфейс на немецком (по умолчанию), английском и русском — программа, веб-пульт, установщик, проверка запуска и мобильное приложение. Переключение: меню «🌐 Sprache / Language / Язык» или «Einstellungen → Optionen». Выбор сохраняется в настройках.

Die Oberfläche ist auf Deutsch (Standard), Englisch und Russisch verfügbar. Umschalten über das Menü „🌐 Sprache / Language / Язык“ oder „Einstellungen → Optionen“.

The user interface is available in German (default), English and Russian. Switch via the “🌐 Sprache / Language / Язык” menu or “Einstellungen → Optionen”.

## Мобильный пульт (Android)

Приложение **FerroMix Remote** управляет FerroMix с телефона по Wi-Fi: Cut, Quick Play, переходы и T-bar, выбор входов с миниатюрами, оверлеи, громкость, запись и трансляция, отдельный экран для презентаций (листание в том числе кнопками громкости).

1. Скачайте `FerroMix-Remote-<версия>.apk` со страницы [Releases](https://github.com/Xaika1/ferromix/releases/latest) на телефон и установите (Android 8.0+, разрешите установку из этого источника).
2. В FerroMix откройте «Hilfe → Mobile Fernsteuerung (QR)» или кнопку 📱 внизу.
3. В приложении нажмите «QR-Code scannen» — или выберите компьютер из списка найденных в сети и введите PIN.

Телефон и компьютер должны быть в одной сети Wi-Fi. При первом запуске Windows спросит, разрешить ли FerroMix доступ к сети, — разрешите для частных сетей. Доступ с других устройств защищён PIN-кодом (меняется в том же окне).

APK собирается автоматически в GitHub Actions (`.github/workflows/android.yml`) из папки `android/`: при каждом изменении — как артефакт сборки, при публикации релиза — прикрепляется к релизу.

## Презентации и сайты

Вход «📑 Präsentation / Webseiten» показывает слайды из:

- PDF (страницы рендерит Poppler: `pdftoppm`/`pdfinfo`; в Windows-сборку он уже встроен);
- PowerPoint (`.pptx`, `.ppt`, `.ppsx`, `.pps`, `.pptm`, `.potx`) — отдельная вкладка «📊 PowerPoint» в окне добавления входа (или меню «Eingänge → PowerPoint hinzufügen…»). На Windows, если установлен Microsoft PowerPoint, слайды выгружает сам PowerPoint — с оригинальными шрифтами и вёрсткой; иначе используется LibreOffice. Скрытые слайды пропускаются, анимации внутри слайдов не воспроизводятся;
- ODP / Word / Excel (через LibreOffice);
- изображений и папок с изображениями;
- сайтов (снимок страницы через Microsoft Edge, который есть в Windows, либо Chrome/Firefox/Chromium; можно задать высоту страницы для прокрутки и автообновление).

Листание: кнопки ⏮ ◀ ▶ ⏭ под предпросмотром/выходом, клавиши →/PageDown, ←/PageUp, ↑/↓ — прокрутка страницы, автосмена по таймеру. API: `NextItem`, `PreviousItem`, `SelectIndex&Value=N`, `LastItem`, `ScrollUp`, `ScrollDown`, `SetScroll&Value=0..100`; добавление: `AddInput&Value=Presentation|файл.pdf|https://сайт`.

## Проверка запуска с журналом

Скрипт проверки нужен, когда программа не запускается, сразу закрывается, показывает чёрный экран, не открывает PDF/сайты или не пишет/не транслирует. Он собирает всё нужное для диагностики в один текстовый журнал.

### Что проверяется

1. Версия программы, дата сборки, коммит (если запуск из папки проекта).
2. Система: ОС, ядро/версия Windows, тип сессии (Wayland/X11), видеокарты, объём памяти.
3. GStreamer: версия и наличие нужных элементов — декодирование, кодировщики H.264/AAC, контейнеры MP4/MKV/FLV/TS, RTMP/SRT, захват экрана и камеры. В Windows — наличие DLL плагинов в папке программы.
4. Презентации: Poppler (`pdftoppm`, `pdfinfo`) для PDF, Microsoft PowerPoint (Windows) и LibreOffice для PowerPoint/ODP, браузер для сайтов.
5. Файл настроек `settings.json` (ключи трансляций заменяются на `***`).
6. Запуск FerroMix с подробными логами (`GST_DEBUG=2`, `RUST_BACKTRACE=1`) и ожидание ответа веб-API (до 30 с).
7. После закрытия программы — код выхода с расшифровкой (например, `0xC0000135` — не найдена DLL, `0xC0000005` — ошибка доступа к памяти, часто видеодрайвер) и полный вывод программы.
8. Windows: последние установленные обновления, установки за 7 дней, ожидание перезагрузки; если программа упала вскоре после обновления — подсказка перезагрузить ПК.
9. Windows: записи «Ошибка приложения» о `ferromix.exe` из журнала событий — в них указан модуль, на котором произошло падение (например, `ig9icd64.dll` — драйвер Intel).

### Windows

1. Откройте меню «Пуск» → папка FerroMix → «FerroMix Startprüfung (Protokoll)» / «FerroMix — проверка запуска (журнал)». В портативной версии — дважды щёлкните `FerroMix-check.cmd` в папке программы.
2. Откроется консоль с ходом проверки, затем окно FerroMix.
3. Повторите действие, при котором возникает проблема, и закройте FerroMix — журнал допишется, консоль покажет путь к нему.

Для автотеста из консоли: `powershell -ExecutionPolicy Bypass -File check-launch.ps1 -Quick` (параметры `-Timeout 60`, `-Exe путь\к\ferromix.exe`).

Журнал: `%LOCALAPPDATA%\FerroMix\logs\launch-ДАТА_ВРЕМЯ.log` (вставьте этот путь в адресную строку Проводника).

### Linux

Из папки проекта:

```
./check-launch.sh            # запустить, проверить и оставить работать
./check-launch.sh --quick    # запустить, проверить и сразу закрыть
./check-launch.sh --bin ~/.local/bin/ferromix   # проверить установленную копию
```

Если собранного файла нет, скрипт сам выполнит `cargo build --release`. Таймаут ожидания API меняется переменной `FERROMIX_CHECK_TIMEOUT=60`, уровень логов GStreamer — `GST_DEBUG=3` (больше подробностей).

Журнал: `~/.local/state/ferromix/logs/launch-ДАТА_ВРЕМЯ.log` — путь выводится в конце.

### Как читать результат

| Строка в журнале | Что значит | Что делать |
|---|---|---|
| `РЕЗУЛЬТАТ / ERGEBNIS: OK` | программа запустилась, веб-API отвечает | всё в порядке; если проблема в конкретной функции — смотрите раздел «Вывод программы» |
| `процесс работает, но веб-API не ответил` | окно открылось, но API выключен или все порты 8088–8097 заняты | включить «Веб-API» в Einstellungen → Optionen или освободить порт |
| `FAIL — процесс завершился при запуске` | программа упала сразу | смотреть код выхода, раздел «Журнал событий Windows» (имя сбойного модуля) и последние строки «Вывод программы»; в Linux — `coredumpctl info` |
| пустой «Вывод программы» и сбойный модуль — DLL видеодрайвера | окно не создаётся из-за драйвера | обновить видеодрайвер (для Intel — Intel Driver & Support Assistant или Центр обновления Windows) |
| `[--]` у элемента GStreamer | не хватает плагина | Windows: переустановить FerroMix (GStreamer входит в сборку); Linux: `sudo pacman -S gst-plugins-good gst-plugins-bad gst-plugins-ugly gst-libav` |
| `[--] pdftoppm` | PDF-презентации не будут работать | Windows: переустановить FerroMix (Poppler входит в сборку); Linux: `sudo pacman -S poppler` |
| `[--] Microsoft PowerPoint` и `[--] LibreOffice` | не откроются PowerPoint/ODP | установить Microsoft PowerPoint или LibreOffice, либо сохранить презентацию в PDF |
| `[--] Microsoft PowerPoint`, но `[ok] LibreOffice` | PowerPoint покажется через LibreOffice | всё работает; вёрстка может немного отличаться от оригинала |
| `[--] браузер для сайтов` | сайты в презентации не покажутся | Windows: Edge есть в системе — проверьте, не удалён ли он, или установите Chrome/Firefox; Linux: Chromium/Firefox |

Для сообщения об ошибке приложите файл журнала целиком — в нём нет ключей трансляций, но есть пути к файлам и адреса потоков, просмотрите его перед отправкой.

## Веб-API

`http://localhost:8088/api/?Function=...` — функции в стиле vMix (Cut, Fade, AddInput, StartRecording и др.), веб-пульт на `http://localhost:8088/`.

Запросы с других устройств требуют PIN: параметр `pin=` или заголовок `X-FerroMix-Pin`. Без PIN доступны `/api/info` и страница веб-пульта. Дополнительно: `/api/json` (состояние), `/api/update` (проверка обновлений), `/api/frame?src=program|preview&w=480` и `/api/thumb?input=N` (JPEG-кадры), поиск в сети — UDP-порт 53588 (`FERROMIX_DISCOVER`).
## Сборка под Windows в GitHub Actions

Установщик и портативный архив собираются автоматически (`.github/workflows/windows.yml`) на `windows-latest`:

- при каждом push в `master` — результат в артефакте `FerroMix-<версия>-windows` на странице запуска во вкладке [Actions](https://github.com/Xaika1/ferromix/actions/workflows/windows.yml);
- при публикации релиза — `FerroMix-<версия>-Setup-x64.exe`, `FerroMix-<версия>-windows-x64.zip` и `FerroMix-install-deps.cmd` прикрепляются к релизу; к уже существующему релизу — через «Run workflow» с полем `release_tag`;
- вручную — кнопка «Run workflow» там же.

Сборка сама скачивает GStreamer для Windows (MinGW, версия в `GST_VERSION`, проверяется SHA256) и Poppler из [poppler-windows](https://github.com/oschwartz10612/poppler-windows/releases), компилирует FerroMix под `x86_64-pc-windows-gnu`, собирает установщик NSIS и выполняет пробный запуск `check-launch.ps1 -Quick` — его журнал сохраняется в артефакте `launch-log` (у сервера сборки нет видеокарты, поэтому этот шаг ошибку сборки не вызывает).

## Сборка под Windows локально (кросс-компиляция в Docker на Linux)

```
./build-windows.sh gstreamer-1.0-mingw-x86_64-1.28.8.exe
```

Poppler для Windows берётся из `../ferromix-wbuild/poppler/bin` (или из папки в переменной `POPPLER_DIR`) — это `pdftoppm.exe`, `pdfinfo.exe` и их DLL из [poppler-windows](https://github.com/oschwartz10612/poppler-windows/releases).

Результат в `target/wincross/dist/`:

- `FerroMix-<версия>-Setup-x64.exe` — установщик;
- `FerroMix-windows-x64.zip` — портативная версия (`FerroMix.cmd`, проверка запуска — `FerroMix-check.cmd`).

## Linux

Нужны Rust (rustup), GStreamer с плагинами good/bad/ugly и libav, для PDF — poppler.

```
./install-linux.sh   # сборка + ярлык в меню приложений
./ferromix.sh        # запуск из папки проекта (пересобирает при изменениях)
./check-launch.sh    # проверка запуска с журналом
```
