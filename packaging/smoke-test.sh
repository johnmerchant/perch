#!/bin/sh
set -eu

src=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1
export XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config"
mkdir -m700 "$XDG_RUNTIME_DIR"

status=0

qml=${QML:-}
[ -n "$qml" ] || for c in qml6 qml-qt6 /usr/lib/qt6/bin/qml /usr/lib64/qt6/bin/qml /usr/libexec/qt6/bin/qml qml; do
    if command -v "$c" >/dev/null 2>&1; then qml=$(command -v "$c"); break; fi
done
if [ -n "$qml" ]; then
    imports='import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import org.kde.kirigamiaddons.dateandtime as DateAndTime
import org.kde.notification
import Qt.labs.platform as Platform
import QtMultimedia
import QtQuick.Effects
import QtQuick.Dialogs
import QtCore'
    types=$(cat "$src"/qml/*.qml |
        grep -o '\b\(Kirigami\|FormCard\|DateAndTime\|Platform\)\.[A-Z][A-Za-z]*\s*{' |
        sed 's/\s*{$//' | sort -u)
    types="$types Notification NotificationAction MediaPlayer AudioOutput VideoOutput MultiEffect FileDialog Settings"
    {
        echo "$imports"
        echo 'Item {'
        echo '    Component.onCompleted: {'
        echo '        let failed = 0'
        for t in $types; do
            cat <<EOF
        try {
            Qt.createQmlObject('$(echo "$imports" | sed 's/$/\\n/' | tr -d '\n')Item { Component { $t {} } }', this, "$t")
        } catch (e) {
            console.error("FAIL $t: " + (e.qmlErrors ? e.qmlErrors.map(x => x.message).join("; ") : e)); failed++
        }
EOF
        done
        echo '        console.info("checked types: " + failed + " failed")'
        echo '        Qt.exit(failed ? 1 : 0)'
        echo '    }'
        echo '}'
    } > "$work/types.qml"
    echo "== QML types ($qml)"
    if "$qml" "$work/types.qml"; then echo "ok"; else echo "FAILED: QML types"; status=1; fi
else
    echo "== QML types: skipped, no qml tool"
fi

echo "== start-up"
on_a_private_bus=
if [ "${SMOKE_DBUS:-}" != session ] && command -v dbus-run-session >/dev/null 2>&1; then
    on_a_private_bus=dbus-run-session
fi
set +e
PERCH_SCREENSHOT="$work/shot.png" PERCH_SCREENSHOT_DELAY=3000 \
    timeout 60 $on_a_private_bus "${PERCH:-perch}" > "$work/log" 2>&1
code=$?
set -e
cat "$work/log"
if [ $code -ne 0 ] || [ ! -s "$work/shot.png" ]; then
    echo "FAILED: perch exited $code; screenshot $(test -s "$work/shot.png" && echo saved || echo missing)"
    status=1
elif grep -E 'is not installed|is not a type|Cannot assign to non-existent|failed to load component|module ".*" .*not' "$work/log"; then
    echo "FAILED: QML errors at start-up"
    status=1
else
    echo "ok"
fi

exit $status
