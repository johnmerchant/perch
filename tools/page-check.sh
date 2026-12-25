#!/usr/bin/env bash
# Open every page of Perch against the mock Frigate (tools/mock-frigate) and
# fail on any QML warning or error. Screenshots of each page go to $SHOTS.
# Needs `cargo build` first; builds the mock and its media if missing.
#
#   tools/page-check.sh [PAGE...]          (CI runs this, offscreen)
#
# Environment: SHOTS (default target/page-check), DELAY_MS per page (default
# 8000), PORT for the mock (default 5055),
# QT_QPA_PLATFORM (default offscreen). Runs beside a user's own Perch.
set -euo pipefail
cd "$(dirname "$0")/.."

# Without a session bus (CI), run in a private one, with D-Bus's own config:
# the one in /etc may not exist.
if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
    daemon=$(readlink -f "$(command -v dbus-daemon)")
    exec dbus-run-session --config-file="$(dirname "$daemon")/../share/dbus-1/session.conf" -- "$0" "$@"
fi
pages=("$@")
[ ${#pages[@]} -gt 0 ] || pages=(live review review:detection filter:review filter:explore label:person camera history history:all
    timeline timeline:small playback event movement explore exports system system:cameras
    system:storage system:logs ask askabout share summary settings datepicker export notify
    collapsed:live
    servers addserver zoom popout livepopup detection group:outside columns:2 exports:deliveries01 motionsearch:run
    event:car similar people people:first people:unknown alertrule talk stream preroll update captions captions:review settings)
shots=${SHOTS:-target/page-check}
port=${PORT:-5055}
delay=${DELAY_MS:-8000}
export QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-offscreen}

[ -x target/debug/perch ] || { echo "Build Perch first (cargo build)." >&2; exit 1; }
cargo build --quiet --locked --manifest-path tools/mock-frigate/Cargo.toml
mock=tools/mock-frigate/target/debug/mock-frigate

work=$(mktemp -d)
mock_pid=
cleanup() { [ -n "$mock_pid" ] && kill "$mock_pid" 2>/dev/null; rm -rf "$work"; }
trap cleanup EXIT
"$mock" --port "$port" --media target/mock-frigate > "$work/mock.log" 2>&1 &
mock_pid=$!
for _ in $(seq 600); do
    curl -sf "http://127.0.0.1:$port/api/version" >/dev/null && break
    kill -0 "$mock_pid" 2>/dev/null || { cat "$work/mock.log" >&2; exit 1; }
    sleep 0.5
done

# A fresh profile, connected to the mock without a login.
export XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache XDG_DATA_HOME=$work/data
mkdir -p "$XDG_CONFIG_HOME/perch" "$shots"
cat > "$XDG_CONFIG_HOME/perch/perch.conf" <<CONF
[General]
serverUrl=http://127.0.0.1:$port
gridVideo=true
showTray=false
mediaControls=false
taskBadge=false
CONF
export PERCH_INSTANCE=${PERCH_INSTANCE:--page-check} QT_FORCE_STDERR_LOGGING=1
# "talk" sends a tone: no microphone is opened.
export PERCH_TALK_TONE=1
export QT_LOGGING_RULES='qml.debug=true;js.debug=true;default.debug=false'

failed=0
for page in "${pages[@]}"; do
    name=${page//:/-}
    log=$shots/$name.log
    # "update": the mock answers for GitHub, with a newer Perch.
    unset PERCH_UPDATE_URL
    if [ "$page" = update ]; then
        export PERCH_UPDATE_URL=http://127.0.0.1:$port/releases/latest
        page=live
    fi
    PERCH_PAGE=$page PERCH_SCREENSHOT=$shots/$name.png PERCH_SCREENSHOT_DELAY=$delay \
        timeout $(( delay / 1000 + 30 )) target/debug/perch > "$log" 2>&1 || true
    # QML's own messages name their file. Kirigami notes every page it
    # creates before placing it: that one is not a fault.
    problems=$(grep -E 'qrc:|\.qml:[0-9]+' "$log" \
        | grep -v 'Created graphical object was not placed in the graphics scene' || true)
    if [ ! -s "$shots/$name.png" ]; then
        problems+=$'\n'"no screenshot (did Perch start?)"
    fi
    if [ -n "${problems//[$'\n']/}" ]; then
        failed=1
        echo "✗ $name"
        echo "$problems" | sed '/^$/d; s/^/    /'
    else
        echo "✓ $name"
    fi
done
exit $failed
