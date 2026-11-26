#!/usr/bin/env bash
set -e
DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
(cd "$DIR" && cargo build --release)
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/scalable/apps"
install -m 755 "$DIR/target/release/ferromix" "$HOME/.local/bin/ferromix"
install -m 644 "$DIR/assets/ferromix.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/ferromix.svg"
cat > "$HOME/.local/share/applications/ferromix.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=FerroMix
GenericName=Видеомикшер
Comment=Студия видеомикширования и трансляций
Exec=$HOME/.local/bin/ferromix
Icon=ferromix
Terminal=false
Categories=AudioVideo;Video;Recorder;
StartupWMClass=ferromix
EOF
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
echo "FerroMix установлен: ищите «FerroMix» в меню приложений или запускайте командой ferromix"
