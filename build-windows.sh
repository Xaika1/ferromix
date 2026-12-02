#!/usr/bin/env bash
set -euo pipefail
DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
GST_SRC="${1:?укажите путь к gstreamer-1.0-mingw-x86_64-*.exe или к папке, куда он уже установлен}"
WORK="${2:-$DIR/target/wincross}"
POPPLER_DIR="${POPPLER_DIR:-$DIR/../ferromix-wbuild/poppler/bin}"
mkdir -p "$WORK"
GST_SRC="$(readlink -f "$GST_SRC")"
WORK="$(readlink -f "$WORK")"

if [ -d "$GST_SRC" ]; then
    GST_DIR="$GST_SRC"
else
    GST_DIR="$WORK/gst"
    if ! find "$GST_DIR" -name gstreamer-1.0.pc 2>/dev/null | grep -q .; then
        command -v wine >/dev/null || { echo "Нужен wine для установки GStreamer: sudo pacman -S wine"; exit 1; }
        mkdir -p "$GST_DIR"
        WINEPREFIX="$WORK/wineprefix" WINEDEBUG=-all wine "$GST_SRC" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER \
            /TYPE=devel "/DIR=Z:$(echo "$GST_DIR" | tr / '\\')" >/dev/null 2>&1 || true
        find "$GST_DIR" -name gstreamer-1.0.pc | grep -q . || { echo "Не удалось установить GStreamer в $GST_DIR"; exit 1; }
    fi
fi

POPPLER_MOUNT=()
if [ -f "$POPPLER_DIR/pdftoppm.exe" ]; then
    POPPLER_MOUNT=(-v "$(readlink -f "$POPPLER_DIR")":/poppler:ro)
else
    echo "Внимание: Poppler для Windows не найден в $POPPLER_DIR — PDF-презентации в сборке работать не будут"
fi

IMAGE=ferromix-wincross:2
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$DIR/Cargo.toml" | head -1)"

if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
    docker build -t "$IMAGE" - <<'EOF'
FROM rust:1-trixie
RUN apt-get update && apt-get install -y --no-install-recommends gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 pkg-config zip nsis binutils-mingw-w64-x86-64 && rm -rf /var/lib/apt/lists/*
RUN rustup target add x86_64-pc-windows-gnu
EOF
fi

docker run --rm -u "$(id -u):$(id -g)" \
    -v "$DIR":/src:ro -v "$GST_DIR":/gstsrc:ro -v "$WORK":/work "${POPPLER_MOUNT[@]}" \
    -e HOME=/work -e VERSION="$VERSION" "$IMAGE" bash -euo pipefail -c '
cd /work
rm -rf /work/gstroot && cp -r /gstsrc /work/gstroot
PC=$(find /work/gstroot -name gstreamer-1.0.pc | head -1)
ROOT=$(cd "$(dirname "$PC")/../.." && pwd)
for f in "$ROOT"/lib/pkgconfig/*.pc; do sed -i "s|^prefix=.*|prefix=$ROOT|" "$f"; done
export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_PATH="$ROOT/lib/pkgconfig" PKG_CONFIG_LIBDIR="$ROOT/lib/pkgconfig"
export CARGO_HOME=/work/cargo CARGO_TARGET_DIR=/work/target
rm -rf proj && mkdir proj && cp -r /src/Cargo.toml /src/Cargo.lock /src/build.rs /src/src /src/assets proj/
cd proj && cargo build --release --target x86_64-pc-windows-gnu
OUT=/work/dist/FerroMix
rm -rf /work/dist && mkdir -p "$OUT/bin" "$OUT/lib" "$OUT/libexec"
cp /work/target/x86_64-pc-windows-gnu/release/ferromix.exe "$OUT/bin/"
cp "$ROOT"/bin/*.dll "$OUT/bin/"
mkdir -p "$OUT/lib/gstreamer-1.0"
cp "$ROOT"/lib/gstreamer-1.0/*.dll "$OUT/lib/gstreamer-1.0/"
[ -d "$ROOT/lib/gio/modules" ] && mkdir -p "$OUT/lib/gio/modules" && cp "$ROOT"/lib/gio/modules/*.dll "$OUT/lib/gio/modules/" || true
[ -d "$ROOT/libexec/gstreamer-1.0" ] && cp -r "$ROOT/libexec/gstreamer-1.0" "$OUT/libexec/" || true
[ -d "$ROOT/etc/ssl" ] && mkdir -p "$OUT/etc" && cp -r "$ROOT/etc/ssl" "$OUT/etc/" || true
if [ -d /poppler ]; then
    mkdir -p "$OUT/poppler/bin" && cp /poppler/* "$OUT/poppler/bin/"
    printf "Poppler (pdftoppm, pdfinfo) — GPL, https://poppler.freedesktop.org/\r\nWindows build: https://github.com/oschwartz10612/poppler-windows\r\n" > "$OUT/poppler/README.txt"
fi
printf "@echo off\r\nstart \"\" \"%%~dp0bin\\\\ferromix.exe\"\r\n" > "$OUT/FerroMix.cmd"
cp /work/proj/assets/check-launch.ps1 "$OUT/check-launch.ps1"
printf "@echo off\r\nchcp 65001 >nul\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%%~dp0check-launch.ps1\" %%*\r\necho.\r\npause\r\n" > "$OUT/FerroMix-check.cmd"
cp /work/proj/assets/install-deps.cmd "$OUT/FerroMix-install-deps.cmd"
cp /work/proj/assets/install-deps.cmd /work/dist/FerroMix-install-deps.cmd
cd /work/dist && rm -f FerroMix-windows-x64.zip && zip -qr9 FerroMix-windows-x64.zip FerroMix
cp /work/proj/assets/installer.nsi /work/proj/assets/ferromix.ico /work/dist/
makensis -V2 -DVERSION="$VERSION" -DSRCDIR=FerroMix -DOUTFILE="FerroMix-$VERSION-Setup-x64.exe" installer.nsi
rm -f installer.nsi ferromix.ico
'
echo "Готово:"
echo "  установщик: $WORK/dist/FerroMix-$VERSION-Setup-x64.exe"
echo "  портативный архив: $WORK/dist/FerroMix-windows-x64.zip"
