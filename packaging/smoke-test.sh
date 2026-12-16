#!/bin/sh
# Check an installed Perch package: every QML type the UI uses from Kirigami,
# Kirigami Addons, KNotifications and Qt.labs.platform resolves with the
# distribution's versions, and the app starts and draws its first page.
# Run it from the source tree, after installing the package:
#
#   packaging/smoke-test.sh
#
# Needs Qt's `qml` tool (from the Qt Declarative tools package) for the type
# check, and dbus-run-session if available. Nothing needs a display or a
# Frigate server.
set -eu

src=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1
export XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config"
mkdir -m700 "$XDG_RUNTIME_DIR"

status=0

# Temporary: qml/TrayPopup.qml still imports org.kde.layershell, which is on
# its way out and so is not a package dependency. While the import is there,
# install it for the test only. Delete this block once it is gone.
if grep -q 'org\.kde\.layershell' "$src"/qml/*.qml; then
    echo "== installing layer-shell-qt for the test (qml/ still imports it)"
    if command -v apt-get >/dev/null; then
        apt-get install -y --no-install-recommends qml6-module-org-kde-layershell
    elif command -v dnf >/dev/null; then
        dnf -y install layer-shell-qt
    elif command -v zypper >/dev/null; then
        zypper --non-interactive install --no-recommends layer-shell-qt6-imports
    elif command -v pacman >/dev/null; then
        pacman -S --noconfirm --needed layer-shell-qt
    else
        echo "   no package manager here; start-up will fail on the import"
    fi
fi

# 1. Types. Each `Alias.Type` the UI uses is compiled inside a Component (so
#    nothing is shown); an unknown type or a too-old module fails.
qml=
for c in qml6 qml-qt6 /usr/lib/qt6/bin/qml /usr/lib64/qt6/bin/qml /usr/libexec/qt6/bin/qml qml; do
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
import QtQuick.Dialogs
import QtCore'
    types=$(cat "$src"/qml/*.qml |
        grep -o '\b\(Kirigami\|FormCard\|DateAndTime\|Platform\)\.[A-Z][A-Za-z]*\s*{' |
        sed 's/\s*{$//' | sort -u)
    types="$types Notification NotificationAction MediaPlayer AudioOutput VideoOutput FileDialog Settings"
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

# 2. Start-up: the window, the connect page, the tray and notifications load,
#    and the screenshot hook saves the window and quits.
echo "== start-up"
run=
command -v dbus-run-session >/dev/null 2>&1 && run=dbus-run-session
set +e
PERCH_SCREENSHOT="$work/shot.png" PERCH_SCREENSHOT_DELAY=3000 \
    timeout 60 $run "${PERCH:-perch}" > "$work/log" 2>&1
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
