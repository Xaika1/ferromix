#!/usr/bin/env bash
set -e
DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
BIN="$DIR/target/release/ferromix"
if [ ! -x "$BIN" ] || [ -n "$(find "$DIR/src" "$DIR/Cargo.toml" -newer "$BIN" 2>/dev/null | head -1)" ]; then
    [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
    (cd "$DIR" && cargo build --release)
fi
exec "$BIN" "$@"
