#!/usr/bin/env bash
set -u

usage() {
    cat <<'EOF'
FerroMix — проверка запуска с журналом / Startprüfung mit Protokoll

  ./check-launch.sh           запустить, проверить и оставить работать до закрытия окна
  ./check-launch.sh --quick   запустить, проверить и сразу закрыть (автотест)
  ./check-launch.sh --bin ПУТЬ   проверить конкретный исполняемый файл

Переменные: GST_DEBUG (по умолчанию 2), FERROMIX_CHECK_TIMEOUT (по умолчанию 30 с).
Журналы: ${XDG_STATE_HOME:-~/.local/state}/ferromix/logs/
EOF
}

DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
QUICK=0
BIN=""
while [ $# -gt 0 ]; do
    case "$1" in
        --quick) QUICK=1 ;;
        --bin) BIN="${2:-}"; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Неизвестный параметр: $1"; usage; exit 2 ;;
    esac
    shift
done

TIMEOUT="${FERROMIX_CHECK_TIMEOUT:-30}"
LOGDIR="${XDG_STATE_HOME:-$HOME/.local/state}/ferromix/logs"
mkdir -p "$LOGDIR"
STAMP="$(date +%Y-%m-%d_%H-%M-%S)"
LOG="$LOGDIR/launch-$STAMP.log"
APPLOG="$LOGDIR/launch-$STAMP.app.log"

say() { printf '%s\n' "$*" | tee -a "$LOG"; }
section() { say ""; say "=== $* ==="; }
have() { command -v "$1" >/dev/null 2>&1; }
check() {
    if eval "$2" >/dev/null 2>&1; then say "  [ok]  $1"; else say "  [--]  $1${3:+  ($3)}"; fi
}

if [ -z "$BIN" ]; then
    for c in "$DIR/target/release/ferromix" "$HOME/.local/bin/ferromix" "$(command -v ferromix 2>/dev/null)"; do
        if [ -n "$c" ] && [ -x "$c" ]; then BIN="$c"; break; fi
    done
fi
if [ -z "$BIN" ] && [ -f "$DIR/Cargo.toml" ]; then
    [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
    say "Сборка FerroMix (cargo build --release)…"
    (cd "$DIR" && cargo build --release) 2>&1 | tee -a "$LOG"
    BIN="$DIR/target/release/ferromix"
fi
if [ -z "$BIN" ] || [ ! -x "$BIN" ]; then
    say "ОШИБКА / FEHLER: исполняемый файл FerroMix не найден"
    exit 1
fi

section "FerroMix — проверка запуска / Startprüfung  $(date '+%Y-%m-%d %H:%M:%S')"
say "Файл:       $BIN"
say "Изменён:    $(date -r "$BIN" '+%Y-%m-%d %H:%M:%S')  ($(du -h "$BIN" | cut -f1))"
[ -f "$DIR/Cargo.toml" ] && say "Версия:     $(sed -n 's/^version = "\(.*\)"/\1/p' "$DIR/Cargo.toml" | head -1)"
[ -d "$DIR/.git" ] && say "Коммит:     $(git -C "$DIR" log -1 --format='%h %s' 2>/dev/null)"

section "Система / System"
say "ОС:         $(. /etc/os-release 2>/dev/null; echo "${PRETTY_NAME:-unbekannt}")"
say "Ядро:       $(uname -sr)"
say "Сессия:     ${XDG_SESSION_TYPE:-?}  WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-}  DISPLAY=${DISPLAY:-}"
say "Рабочий стол: ${XDG_CURRENT_DESKTOP:-?}"
if have lspci; then
    lspci 2>/dev/null | grep -Ei 'vga|3d|display' | while IFS= read -r l; do say "GPU:        $l"; done
fi
say "Память:     $(free -h 2>/dev/null | awk '/^Mem|^Speicher|^Память/ {print $2" всего, "$7" свободно"}')"

section "GStreamer"
if have gst-inspect-1.0; then
    say "  $(gst-inspect-1.0 --version | head -2 | tail -1)"
    for el in uridecodebin videotestsrc videoconvert appsink audioconvert mp4mux matroskamux flvmux mpegtsmux \
              x264enc avenc_aac rtmp2sink srtsink h264parse avdec_h264 autoaudiosink pipewiresrc v4l2src v4l2sink ximagesrc; do
        check "$el" "gst-inspect-1.0 --exists $el"
    done
else
    say "  [--]  gst-inspect-1.0 не найден (пакет gstreamer)"
fi

section "Презентации / Präsentationen"
check "pdftoppm (PDF)" "have pdftoppm" "пакет poppler"
check "pdfinfo (PDF)" "have pdfinfo" "пакет poppler"
check "LibreOffice (PowerPoint/ODP)" "have soffice || have libreoffice" "необязательно"
BROWSER=""
for b in chromium chromium-browser google-chrome-stable google-chrome microsoft-edge-stable brave firefox; do
    if have "$b"; then BROWSER="$b"; break; fi
done
if [ -n "$BROWSER" ]; then say "  [ok]  браузер для сайтов: $BROWSER"; else say "  [--]  браузер для сайтов не найден"; fi

section "Настройки / Einstellungen"
CFG="${XDG_CONFIG_HOME:-$HOME/.config}/ferromix/settings.json"
if [ -f "$CFG" ]; then
    say "$CFG"
    sed -E 's/("key"[[:space:]]*:[[:space:]]*")[^"]+"/\1***"/g' "$CFG" | tee -a "$LOG"
else
    say "$CFG — нет (будут настройки по умолчанию)"
fi

section "Запуск / Start"
export GST_DEBUG="${GST_DEBUG:-2}"
export RUST_BACKTRACE=1
say "GST_DEBUG=$GST_DEBUG RUST_BACKTRACE=1"
say "Вывод программы: $APPLOG"
START=$(date +%s)
"$BIN" >"$APPLOG" 2>&1 &
PID=$!
say "PID $PID"

STATUS="FAIL"
PORT=""
for _ in $(seq 1 $((TIMEOUT * 2))); do
    if ! kill -0 "$PID" 2>/dev/null; then break; fi
    PORT="$(grep -oE 'localhost:[0-9]+' "$APPLOG" 2>/dev/null | head -1 | cut -d: -f2)"
    if [ -n "$PORT" ] && have curl; then
        JSON="$(curl -s --max-time 3 "http://localhost:$PORT/api/json" || true)"
        case "$JSON" in
            *'"inputs"'*)
                STATUS="OK"
                say "Веб-API отвечает на порту $PORT"
                say "Состояние: $JSON"
                break ;;
        esac
    fi
    sleep 0.5
done

if [ "$STATUS" = "OK" ]; then
    say "РЕЗУЛЬТАТ / ERGEBNIS: OK — FerroMix запущен за $(( $(date +%s) - START )) с"
elif kill -0 "$PID" 2>/dev/null; then
    STATUS="RUNNING"
    say "РЕЗУЛЬТАТ / ERGEBNIS: процесс работает, но веб-API не ответил за $TIMEOUT с (API выключен в настройках или порт занят)"
else
    say "РЕЗУЛЬТАТ / ERGEBNIS: FAIL — процесс завершился при запуске"
fi

if [ "$QUICK" = 1 ] && kill -0 "$PID" 2>/dev/null; then
    say "Режим --quick: закрываю FerroMix"
    kill "$PID" 2>/dev/null
    for _ in $(seq 1 20); do kill -0 "$PID" 2>/dev/null || break; sleep 0.5; done
    kill -9 "$PID" 2>/dev/null
elif kill -0 "$PID" 2>/dev/null; then
    say "FerroMix работает. Закройте окно программы — журнал допишется автоматически."
fi
wait "$PID" 2>/dev/null
CODE=$?

section "Завершение / Beendet"
say "Код выхода: $CODE  (время работы $(( $(date +%s) - START )) с)"
if [ "$CODE" -ge 128 ] && [ "$STATUS" != "OK" ]; then
    say "Процесс убит сигналом $((CODE - 128)). Подробности: coredumpctl info $PID"
fi

section "Вывод программы / Programmausgabe"
cat "$APPLOG" >>"$LOG"
tail -n 25 "$APPLOG"
rm -f "$APPLOG"

echo
echo "Журнал / Protokoll: $LOG"
[ "$STATUS" = "FAIL" ] && exit 1
exit 0
