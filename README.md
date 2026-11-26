# FerroMix

Учебная студия видеомикширования и трансляций в стиле vMix, написанная на Rust (egui + GStreamer). Linux и Windows.

Подробности о функциях и проверке — в файле «Состояние проекта.docx».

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

Результат: `target/wincross/dist/FerroMix-windows-x64.zip`.

## Веб-API

`http://localhost:8088/api/?Function=...` — функции в стиле vMix (Cut, Fade, AddInput, StartRecording и др.), веб-пульт на `http://localhost:8088/`.
