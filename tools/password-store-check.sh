#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

usage="usage: $0 none|gnome-keyring|kwallet6"
store=${1:?$usage}
if [ -z "${PERCH_STORE_CHECK:-}" ]; then
    PERCH_STORE_CHECK=1 exec dbus-run-session -- "$0" "$@"
fi
perch=${PERCH:-perch}
mock=${MOCK:-tools/mock-frigate/target/debug/mock-frigate}
port=${PORT:-5058}

work=$(mktemp -d)
pids=()
cleanup() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null || true; done; rm -rf "$work"; }
trap cleanup EXIT
export HOME=$work/home XDG_RUNTIME_DIR=$work/run
export XDG_CONFIG_HOME=$HOME/.config XDG_DATA_HOME=$HOME/.local/share XDG_CACHE_HOME=$HOME/.cache
export QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1 PERCH_INSTANCE=-store-check
mkdir -p "$XDG_CONFIG_HOME/perch" "$XDG_DATA_HOME/kwalletd" "$XDG_CACHE_HOME"
mkdir -m700 "$XDG_RUNTIME_DIR"

fail() {
    echo "✗ $store: $1" >&2
    tail -n 30 "$work"/*.log >&2
    exit 1
}
store_runs() {
    dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.ListNames |
        grep -q '"org.freedesktop.secrets"'
}
within() {
    local seconds=$1
    shift
    for _ in $(seq $(( seconds * 2 ))); do
        "$@" && return
        sleep 0.5
    done
    return 1
}

case $store in
    none) ;;
    gnome-keyring)
        printf 'any password' | gnome-keyring-daemon --unlock --components=secrets > "$work/store.log" 2>&1 ;;
    kwallet6)
        printf '[Wallet]\nEnabled=true\nFirst Use=false\n' > "$XDG_CONFIG_HOME/kwalletrc"
        daemon=$(command -v ksecretd || command -v kwalletd6)
        python3 tools/unlock-kwallet.py "$daemon" "$work" > "$work/store.log" 2>&1 &
        pids+=($!) ;;
    *) echo "$usage" >&2; exit 2 ;;
esac
[ "$store" = none ] || within 20 store_runs || fail "the password store did not start"

media=$work/media
mkdir -p "$media/backyard/still"
touch "$media/backyard/still/moved-small.jpg"
"$mock" --auth --port "$port" --media "$media" > "$work/mock.log" 2>&1 &
pids+=($!)
printf '[General]\nserverUrl=http://127.0.0.1:%s\nusername=admin\ngridVideo=false\nupdateCheck=false\n' "$port" \
    > "$XDG_CONFIG_HOME/perch/perch.conf"

status() { "$perch" --tray-status cameras; }
running() { status | grep -q '"running":true'; }
signed_in() { status | grep -q '"connected":true'; }
start() {
    "$@" "$perch" > "$work/perch.log" 2>&1 &
    app=$!
    pids+=("$app")
    within 30 running || fail "Perch did not start"
}
stop() {
    kill "$app"
    wait "$app" 2>/dev/null || true
}

start env PERCH_SIGN_IN='any password'
within 30 signed_in || fail "could not sign in"
echo "✓ $store: signed in"
stop

start env
if [ "$store" = none ]; then
    if within 10 signed_in; then fail "signed in again with no password store"; fi
    echo "✓ $store: asks for the password again"
else
    within 30 signed_in || fail "did not remember the password"
    echo "✓ $store: remembered the password"
fi
stop
