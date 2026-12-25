#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -z "${PERCH_PLASMA_CHECK:-}" ]; then
    run=$(mktemp -d)
    trap 'rm -rf "$run"' EXIT
    cat > "$run/bus-without-services.conf" <<CONF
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
    PERCH_PLASMA_CHECK=1 XDG_RUNTIME_DIR=$run dbus-run-session --config-file="$run/bus-without-services.conf" -- "$0" "$@"
    exit
fi
shots=$(realpath -m "${SHOTS:-target/plasma-check}")
port=${PORT:-5056}
delay=${DELAY_MS:-5000}
export QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-offscreen}

[ -x target/debug/perch ] || { echo "Build Perch first (cargo build)." >&2; exit 1; }
cargo build --quiet --locked --manifest-path tools/mock-frigate/Cargo.toml

work=$(mktemp -d)
pids=()
cleanup() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null || true; done; wait; rm -rf "$work"; }
trap cleanup EXIT
tools/mock-frigate/target/debug/mock-frigate --port "$port" --media target/mock-frigate > "$work/mock.log" 2>&1 &
pids+=($!)
for _ in $(seq 600); do
    curl -sf "http://127.0.0.1:$port/api/version" >/dev/null && break
    sleep 0.5
done

export XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache XDG_DATA_HOME=$work/data
mkdir -p "$XDG_CONFIG_HOME/perch" "$shots"
printf '[General]\nserverUrl=http://127.0.0.1:%s\nshowTray=true\n' "$port" > "$XDG_CONFIG_HOME/perch/perch.conf"
export PERCH_INSTANCE=${PERCH_INSTANCE:--plasma-check} QT_FORCE_STDERR_LOGGING=1

sh packaging/install.sh "" "$work/usr" target/debug/perch
"$work/usr/bin/perch" --background > "$shots/perch.log" 2>&1 &
pids+=($!)
for _ in $(seq 60); do
    "$work/usr/bin/perch" --tray-status cameras | jq -e '.cameras | length > 0' >/dev/null && break
    sleep 0.5
done

failed=0
stopped_while_still_drawing=124
check() {
    local name=$1 log=$shots/$1.log problems='' code=0
    shift
    timeout $(( delay / 1000 + 30 )) "$@" > "$log" 2>&1 || code=$?
    problems=$(grep -E "$work/usr.*\.qml:[0-9]+|Shot.qml:[0-9]+|AppletError" "$log" || true)
    if [ "$code" -ne 0 ] && [ "$code" -ne "$stopped_while_still_drawing" ]; then problems+=$'\n'"exit code $code"; fi
    if [ -n "${problems//[$'\n']/}" ]; then
        failed=1
        echo "✗ $name"
        echo "$problems" | sed '/^$/d; s/^/    /'
    else
        echo "✓ $name"
    fi
}
ui=$work/usr/share/plasma/plasmoids/dev.johnmerchant.perch.cameras/contents/ui
shot() {
    local name=$1 file=$2 size=$3 properties=$4
    check "$name" timeout $(( delay / 1000 + 10 )) kqml tools/plasma-check/Shot.qml -- \
        "$file" "$shots/$name.png" "$delay" "$size" "$properties"
    [ -s "$shots/$name.png" ] || { echo "✗ $name drew nothing"; failed=1; }
}
board() {
    local name=$1 size=$2 properties=$3
    shot "$name" "$ui/CameraBoard.qml" "$size" "$properties"
    grep -q 'shot: cameras [1-9]' "$shots/$name.log" || { echo "✗ $name shows no camera"; failed=1; }
}
applet() {
    local name=$1 id=$2 form_factor=$3
    check "$name" timeout $(( delay / 1000 )) plasmoidviewer -f "$form_factor" -a "$work/usr/share/plasma/plasmoids/$id"
}
if [ $# -gt 0 ]; then
    "$@"
    exit $failed
fi
rm -f "$shots"/*.png
board one 480x270 '{}'
board grid 800x450 '{"unchosen":9}'
board tall 300x700 '{"unchosen":9,"showNames":false}'
board live 800x450 '{"unchosen":9,"live":true}'
shot settings "$ui/configGeneral.qml" 640x420 '{}'
wallpaper=$work/usr/share/plasma/wallpapers/dev.johnmerchant.perch.wallpaper/contents/ui
shot wallpaper-settings "$wallpaper/config.qml" 640x620 '{}'
shot wallpaper "$PWD"/tools/plasma-check/Wallpaper.qml 800x450 \
    "{\"file\":\"$wallpaper/main.qml\",\"host\":\"plasmashell\"}"
lock_screen_pictures=$XDG_RUNTIME_DIR/perch-lock
mkdir -p "$lock_screen_pictures"
minute=$(( $(date +%s) / 60 ))
for good_for in $(seq $minute $(( minute + 2 ))); do
    cp target/mock-frigate/front_door/snapshot.jpg "$lock_screen_pictures/$good_for-0"
    cp target/mock-frigate/driveway/snapshot.jpg "$lock_screen_pictures/$good_for-1"
    printf 'P5 1 1 255 \0' > "$lock_screen_pictures/$good_for-2"
done
shot lock-screen "$PWD"/tools/plasma-check/Wallpaper.qml 800x450 \
    "{\"file\":\"$wallpaper/main.qml\",\"host\":\"kscreenlocker_greet\"}"
shot problems "$work/usr/share/plasma/plasmoids/dev.johnmerchant.perch.tray/contents/ui/ProblemList.qml" 400x220 \
    '{"problems":[{"title":"Driveway is offline","text":"Frigate gets no frames from it.","icon":"network-disconnect","since":1700000000},{"title":"Backyard may have moved","text":"It no longer shows its usual view.","icon":"transform-move","since":1700000000}]}'
applet widget dev.johnmerchant.perch.cameras planar
applet widget-panel dev.johnmerchant.perch.cameras horizontal
applet tray dev.johnmerchant.perch.tray planar
exit $failed
