#!/usr/bin/env bash
set -u

usage() {
    cat <<'EOF'
FerroMix — launch check with log / Startprüfung mit Protokoll / проверка запуска с журналом

  ./check-launch.sh              launch, check and keep running until the window is closed
  ./check-launch.sh --quick      launch, check and close right away (automated test)
  ./check-launch.sh --bin PATH   check a specific executable

Environment: GST_DEBUG (default 2), FERROMIX_CHECK_TIMEOUT (default 30 s).
Logs: ${XDG_STATE_HOME:-~/.local/state}/ferromix/logs/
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
        *) echo "Unknown option: $1"; usage; exit 2 ;;
    esac
    shift
done

CFG="${XDG_CONFIG_HOME:-$HOME/.config}/ferromix/settings.json"
LANGSEL="$(grep -oE '"language"[[:space:]]*:[[:space:]]*"[A-Za-z]+"' "$CFG" 2>/dev/null | grep -oE '(De|En|Ru)"$' | tr -d '"')"
L() { case "${LANGSEL:-De}" in En) printf '%s' "$2" ;; Ru) printf '%s' "$3" ;; *) printf '%s' "$1" ;; esac; }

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
    say "$(L "FerroMix wird gebaut (cargo build --release)…" "Building FerroMix (cargo build --release)…" "Сборка FerroMix (cargo build --release)…")"
    (cd "$DIR" && cargo build --release) 2>&1 | tee -a "$LOG"
    BIN="$DIR/target/release/ferromix"
fi
if [ -z "$BIN" ] || [ ! -x "$BIN" ]; then
    say "$(L "FEHLER: FerroMix-Programmdatei nicht gefunden" "ERROR: FerroMix executable not found" "ОШИБКА: исполняемый файл FerroMix не найден")"
    exit 1
fi

section "FerroMix — $(L "Startprüfung" "launch check" "проверка запуска")  $(date '+%Y-%m-%d %H:%M:%S')"
say "$(L "Datei:     " "File:      " "Файл:      ") $BIN"
say "$(L "Geändert:  " "Modified:  " "Изменён:   ") $(date -r "$BIN" '+%Y-%m-%d %H:%M:%S')  ($(du -h "$BIN" | cut -f1))"
[ -f "$DIR/Cargo.toml" ] && say "$(L "Version:   " "Version:   " "Версия:    ") $(sed -n 's/^version = "\(.*\)"/\1/p' "$DIR/Cargo.toml" | head -1)"
[ -d "$DIR/.git" ] && say "$(L "Commit:    " "Commit:    " "Коммит:    ") $(git -C "$DIR" log -1 --format='%h %s' 2>/dev/null)"

section "$(L "System" "System" "Система")"
say "$(L "OS:        " "OS:        " "ОС:        ") $(. /etc/os-release 2>/dev/null; echo "${PRETTY_NAME:-unbekannt}")"
say "$(L "Kernel:    " "Kernel:    " "Ядро:      ") $(uname -sr)"
say "$(L "Sitzung:   " "Session:   " "Сессия:    ") ${XDG_SESSION_TYPE:-?}  WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-}  DISPLAY=${DISPLAY:-}"
say "$(L "Desktop:   " "Desktop:   " "Рабочий стол:") ${XDG_CURRENT_DESKTOP:-?}"
if have lspci; then
    lspci 2>/dev/null | grep -Ei 'vga|3d|display' | while IFS= read -r l; do say "GPU:        $l"; done
fi
say "$(L "Speicher:  " "Memory:    " "Память:    ") $(free -h 2>/dev/null | awk 'NR==2 {print $2" / "$7}')"

section "GStreamer"
if have gst-inspect-1.0; then
    say "  $(gst-inspect-1.0 --version | head -2 | tail -1)"
    for el in uridecodebin videotestsrc videoconvert appsink audioconvert mp4mux matroskamux flvmux mpegtsmux \
              x264enc avenc_aac rtmp2sink srtsink h264parse avdec_h264 autoaudiosink pipewiresrc v4l2src v4l2sink ximagesrc; do
        check "$el" "gst-inspect-1.0 --exists $el"
    done
else
    say "  [--]  gst-inspect-1.0 $(L "nicht gefunden (Paket gstreamer)" "not found (package gstreamer)" "не найден (пакет gstreamer)")"
fi

section "$(L "Präsentationen" "Presentations" "Презентации")"
check "pdftoppm (PDF)" "have pdftoppm" "poppler"
check "pdfinfo (PDF)" "have pdfinfo" "poppler"
check "LibreOffice (PowerPoint/ODP)" "have soffice || have libreoffice" "$(L "optional" "optional" "необязательно")"
BROWSER=""
for b in chromium chromium-browser google-chrome-stable google-chrome microsoft-edge-stable brave firefox; do
    if have "$b"; then BROWSER="$b"; break; fi
done
if [ -n "$BROWSER" ]; then say "  [ok]  $(L "Browser für Webseiten" "browser for websites" "браузер для сайтов"): $BROWSER"; else say "  [--]  $(L "Browser für Webseiten" "browser for websites" "браузер для сайтов")"; fi

section "$(L "Einstellungen" "Settings" "Настройки")"
if [ -f "$CFG" ]; then
    say "$CFG"
    sed -E 's/("(key|remote_pin)"[[:space:]]*:[[:space:]]*")[^"]+"/\1***"/g' "$CFG" | tee -a "$LOG"
else
    say "$CFG — $(L "fehlt (Standardeinstellungen)" "missing (defaults will be used)" "нет (будут настройки по умолчанию)")"
fi

section "$(L "Start" "Launch" "Запуск")"
export GST_DEBUG="${GST_DEBUG:-2}"
export RUST_BACKTRACE=1
say "GST_DEBUG=$GST_DEBUG RUST_BACKTRACE=1"
say "$(L "Programmausgabe" "Program output" "Вывод программы"): $APPLOG"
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
                say "$(L "Web-API antwortet auf Port" "Web API responds on port" "Веб-API отвечает на порту") $PORT"
                say "$(L "Status" "State" "Состояние"): $JSON"
                break ;;
        esac
    fi
    sleep 0.5
done

if [ "$STATUS" = "OK" ]; then
    say "$(L "ERGEBNIS" "RESULT" "РЕЗУЛЬТАТ"): OK — $(L "FerroMix gestartet in" "FerroMix started in" "FerroMix запущен за") $(( $(date +%s) - START )) s"
elif kill -0 "$PID" 2>/dev/null; then
    STATUS="RUNNING"
    say "$(L "ERGEBNIS" "RESULT" "РЕЗУЛЬТАТ"): $(L "Prozess läuft, aber die Web-API antwortete nicht innerhalb von" "process is running, but the web API did not respond within" "процесс работает, но веб-API не ответил за") $TIMEOUT s ($(L "API in den Optionen aus oder Port belegt" "API disabled in options or port in use" "API выключен в настройках или порт занят"))"
else
    say "$(L "ERGEBNIS" "RESULT" "РЕЗУЛЬТАТ"): FAIL — $(L "Prozess wurde beim Start beendet" "process exited during startup" "процесс завершился при запуске")"
fi

if [ "$QUICK" = 1 ] && kill -0 "$PID" 2>/dev/null; then
    say "--quick: $(L "FerroMix wird geschlossen" "closing FerroMix" "закрываю FerroMix")"
    kill "$PID" 2>/dev/null
    for _ in $(seq 1 20); do kill -0 "$PID" 2>/dev/null || break; sleep 0.5; done
    kill -9 "$PID" 2>/dev/null
elif kill -0 "$PID" 2>/dev/null; then
    say "$(L "FerroMix läuft. Schließen Sie das Programmfenster — das Protokoll wird dann vervollständigt." "FerroMix is running. Close the program window — the log will be completed automatically." "FerroMix работает. Закройте окно программы — журнал допишется автоматически.")"
fi
wait "$PID" 2>/dev/null
CODE=$?

section "$(L "Beendet" "Finished" "Завершение")"
say "$(L "Exit-Code" "Exit code" "Код выхода"): $CODE  ($(L "Laufzeit" "run time" "время работы") $(( $(date +%s) - START )) s)"
if [ "$CODE" -ge 128 ] && [ "$STATUS" != "OK" ]; then
    say "$(L "Prozess durch Signal beendet" "process killed by signal" "процесс убит сигналом") $((CODE - 128)). coredumpctl info $PID"
fi

section "$(L "Programmausgabe" "Program output" "Вывод программы")"
cat "$APPLOG" >>"$LOG"
tail -n 25 "$APPLOG"
rm -f "$APPLOG"

echo
echo "$(L "Protokoll" "Log" "Журнал"): $LOG"
[ "$STATUS" = "FAIL" ] && exit 1
exit 0
