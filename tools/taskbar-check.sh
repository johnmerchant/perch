#!/usr/bin/env bash
# Check what Perch gives the task manager, as D-Bus sees it: the number of
# alerts on its icon, playback controls that exist only while a recording is
# open, and the menu's actions starting Perch. Against the mock Frigate, on
# a session bus of its own. Needs `cargo build` first.
#
#   tools/taskbar-check.sh          (CI runs this, offscreen)
#
# Environment: PORT for the mock (default 5057). Runs beside a user's Perch.
set -euo pipefail
cd "$(dirname "$0")/.."
# A bus that starts no services: they would outlive this.
if [ -z "${PERCH_TASKBAR_CHECK:-}" ]; then
    run=$(mktemp -d)
    trap 'rm -rf "$run"' EXIT
    cat > "$run/bus.conf" <<CONF
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:dir=$run</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
CONF
    PERCH_TASKBAR_CHECK=1 XDG_RUNTIME_DIR=$run dbus-run-session --config-file="$run/bus.conf" -- "$0" "$@"
    exit
fi
port=${PORT:-5057}
export QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-offscreen}
[ -x target/debug/perch ] || { echo "Build Perch first (cargo build)." >&2; exit 1; }
cargo build --quiet --locked --manifest-path tools/mock-frigate/Cargo.toml

work=$(mktemp -d)
perch=
pids=()
cleanup() {
    for p in $perch "${pids[@]}"; do kill "$p" 2>/dev/null || true; done
    wait 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT
tools/mock-frigate/target/debug/mock-frigate --port "$port" --media target/mock-frigate > "$work/mock.log" 2>&1 &
pids+=($!)
for _ in $(seq 600); do
    curl -sf "http://127.0.0.1:$port/api/version" >/dev/null && break
    sleep 0.5
done
export XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache XDG_DATA_HOME=$work/data
mkdir -p "$XDG_CONFIG_HOME/perch"
printf '[General]\nserverUrl=http://127.0.0.1:%s\ngridVideo=true\nshowTray=false\n' "$port" \
    > "$XDG_CONFIG_HOME/perch/perch.conf"
export PERCH_INSTANCE=-taskbar-check QT_FORCE_STDERR_LOGGING=1

heard=$work/heard.log
dbus-monitor "type='signal',interface='com.canonical.Unity.LauncherEntry'" \
    "type='signal',path='/org/mpris/MediaPlayer2'" > "$heard" 2>/dev/null &
pids+=($!)
player=org.mpris.MediaPlayer2.dev.johnmerchant.PerchTest

failed=0
within() { # seconds, what, then the test
    local tries=$(( $1 * 5 )) what=$2
    shift 2
    for _ in $(seq "$tries"); do
        if "$@"; then echo "✓ $what"; return; fi
        sleep 0.2
    done
    echo "✗ $what"
    failed=1
}
start() { # page, then arguments
    : > "$heard"
    PERCH_PAGE=$1 target/debug/perch "${@:2}" > "$work/perch.log" 2>&1 &
    perch=$!
}
stop() { kill "$perch" 2>/dev/null || true; wait "$perch" 2>/dev/null || true; perch=; }
call() { dbus-send --session --print-reply=literal --dest="$1" /org/mpris/MediaPlayer2 "${@:2}" 2>/dev/null; }
named() { dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.ListNames | grep -q "$player\""; }
unnamed() { ! named; }
has() { call "$player" org.freedesktop.DBus.Properties.GetAll string:org.mpris.MediaPlayer2.Player | tr '\n' ' ' | grep -qE "$1"; }
ask() { call "$player" "org.mpris.MediaPlayer2.Player.$1" "${@:2}" >/dev/null || true; }
said() { tr '\n' ' ' < "$heard" | grep -qE "$1"; }
badge='application://dev.johnmerchant.PerchTest.desktop.*string "count" +variant +int64 [1-9][0-9]*.*'
running() { target/debug/perch --tray-status | grep -q '"connected":true'; }

echo "== Live"
start livevideo
within 30 "the alerts to review are on the icon" said "$badge"
sleep 3
within 1 "live video is no media player" unnamed
stop

echo "== A live camera"
start camera
sleep 8
within 1 "it is no media player unless wanted" unnamed
stop
sed -i '/^liveControls=/d; /^\[General\]/a liveControls=true' "$XDG_CONFIG_HOME/perch/perch.conf"
start camera
within 30 "wanted, it is one" named
within 1 "it is live" has 'PlaybackStatus +variant +Playing.*|xesam:artist.*Live'
within 1 "it has no length" bash -c "! grep -q mpris:length '$heard'"
title() { call "$player" org.freedesktop.DBus.Properties.GetAll string:org.mpris.MediaPlayer2.Player | tr '\n' ' ' | grep -oE 'xesam:title +variant +[A-Za-z ]+'; }
first=$(title) || true
ask Pause
within 5 "it pauses" has 'PlaybackStatus +variant +Paused'
ask Next
other() { [ -n "$(title)" ] && [ "$(title)" != "$first" ]; }
within 5 "the next camera" other
within 2 "which plays" has 'PlaybackStatus +variant +Playing'
ask Previous
back() { [ "$(title)" = "$first" ]; }
within 5 "and back" back
stop

echo "== A review item"
start playback
within 30 "its recording is a media player" named
within 20 "it plays" has 'PlaybackStatus +variant +Playing'
within 1 "it says what happened" has 'xesam:title +variant +[^ ].* detected|xesam:title +variant +[A-Z]'
within 1 "it has no picture, which would hide the window's" bash -c "! grep -q artUrl '$heard'"
within 1 "there is no next one" has 'CanGoNext +variant +boolean false'
ask Pause
within 5 "it pauses" has 'PlaybackStatus +variant +Paused'
within 2 "and says so" said 'PropertiesChanged.*"Paused"'
ask PlayPause
within 5 "it plays again" has 'PlaybackStatus +variant +Playing'
# Asked again: a player that has only just resumed may miss it.
finished() { ask Seek int64:3600000000; sleep 1; unnamed; }
within 20 "finished, it is no media player" finished
stop

echo "== History"
start history
within 30 "it is a media player" named
within 5 "there is a next one" has 'CanGoNext +variant +boolean true'
# Asked again until the timeline has its items.
previous() { ask Previous; sleep 1; said 'string "xesam:title" +variant +string "[^"]* detected"'; }
within 5 "the one before plays" previous
target/debug/perch --tray section settings
within 5 "left, it is no media player" unnamed
stop

echo "== The menu's actions, with no Perch running"
start '' --tray section review
within 30 "it starts" running
stop
start '' --tray pause 60
within 30 "it starts, with notifications paused" bash -c 'target/debug/perch --tray-status | grep -q "\"paused\":true"'
target/debug/perch --tray resume
within 5 "and resumes them" bash -c 'target/debug/perch --tray-status | grep -q "\"paused\":false"'
stop
if target/debug/perch --tray reviewed nothing; then
    echo "✗ marking something reviewed starts nothing"
    failed=1
else
    echo "✓ marking something reviewed starts nothing"
fi
[ "$failed" -eq 0 ] || tail -40 "$work/perch.log"
exit $failed
