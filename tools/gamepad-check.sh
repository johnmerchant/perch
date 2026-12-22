#!/usr/bin/env bash
# Move the mock Frigate's PTZ camera with a made-up gamepad, and check that
# every way of letting go stops it. No device is needed or touched: Perch
# reads a stand-in tree (PERCH_INPUT_ROOT) whose gamepad is a pipe.
# Needs `cargo build` first. Environment: PORT for the mock (default 5056).
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
    daemon=$(readlink -f "$(command -v dbus-daemon)")
    exec dbus-run-session --config-file="$(dirname "$daemon")/../share/dbus-1/session.conf" -- "$0" "$@"
fi
port=${PORT:-5056}
cargo build --quiet --locked --manifest-path tools/mock-frigate/Cargo.toml

work=$(mktemp -d)
mock_pid='' perch_pid=''
cleanup() {
    [ -n "$perch_pid" ] && kill "$perch_pid" 2>/dev/null
    [ -n "$mock_pid" ] && kill "$mock_pid" 2>/dev/null
    rm -rf "$work"
}
trap cleanup EXIT
tools/mock-frigate/target/debug/mock-frigate --port "$port" --media target/mock-frigate > "$work/mock.log" 2>&1 &
mock_pid=$!
for _ in $(seq 600); do
    curl -sf "http://127.0.0.1:$port/api/version" >/dev/null && break
    kill -0 "$mock_pid" 2>/dev/null || { cat "$work/mock.log" >&2; exit 1; }
    sleep 0.5
done

sys=$work/root/sys/class/input/js0/device
mkdir -p "$sys/capabilities" "$work/root/dev/input" "$work/config/perch"
echo "Test Pad" > "$sys/name"
echo 3003f > "$sys/capabilities/abs"
echo "7cdb000000000000 0 0 0 0" > "$sys/capabilities/key"
pad=$work/root/dev/input/js0
mkfifo "$pad"
cat > "$work/config/perch/perch.conf" <<CONF
[General]
serverUrl=http://127.0.0.1:$port
showTray=false
gamepadPtz=${GAMEPAD:-true}
CONF

export XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache XDG_DATA_HOME=$work/data
export PERCH_INSTANCE=${PERCH_INSTANCE:--gamepad-check} QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-offscreen}
export PERCH_INPUT_ROOT=$work/root QT_FORCE_STDERR_LOGGING=1

plug() { exec 3<>"$pad"; }
unplug() { exec 3>&-; }
# js_event: time, value (little-endian hex), type 2 (axis), number.
stick() { printf "\\x00\\x00\\x00\\x00\\x$1\\x$2\\x02\\x$3" >&3; }
heard=0
# The next command the mock hears must be this one.
expect() {
    heard=$((heard + 1))
    for _ in $(seq 100); do
        got=$(grep '^driveway/ptz ' "$work/mock.log" | sed -n "${heard}p" || true)
        [ -n "$got" ] && break
        sleep 0.1
    done
    if [ "$got" = "driveway/ptz $1" ]; then
        echo "✓ $2: $1"
    else
        echo "✗ $2: wanted $1, got '${got:-nothing}'"; cat "$work/perch.log"; exit 1
    fi
}
start() { # quits by itself after $1 ms
    PERCH_PAGE=camera:driveway PERCH_SCREENSHOT=$work/shot.png PERCH_SCREENSHOT_DELAY=$1 \
        target/debug/perch 3>&- > "$work/perch.log" 2>&1 &
    perch_pid=$!
    for _ in $(seq 200); do
        grep -q 'gamepad: using Test Pad' "$work/perch.log" && return
        sleep 0.1
    done
    echo "✗ the gamepad was not found"; cat "$work/perch.log"; exit 1
}

plug
start 15000
stick 00 00 00
stick 01 80 00; expect MOVE_LEFT "stick pushed left"
stick 00 00 00; expect STOP "stick let go"
stick ff 7f 00; expect MOVE_RIGHT "stick pushed right"
unplug;         expect STOP "gamepad unplugged"
plug
sleep 3
stick 00 00 01
stick ff 7f 01; expect MOVE_DOWN "plugged in again"
wait "$perch_pid" || { echo "✗ Perch failed"; cat "$work/perch.log"; exit 1; }
perch_pid=
expect STOP "Perch quit with the stick held"
if grep -E 'qrc:|\.qml:[0-9]+' "$work/perch.log" | grep -v 'was not placed in the graphics scene'; then exit 1; fi
