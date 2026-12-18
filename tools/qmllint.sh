#!/usr/bin/env bash
# qmllint over Perch's QML, failing on any warning. Needs a build first: it
# lints the module's copies under target/cxxqt, whose qmldir makes App a
# singleton, with the module and Qt's QML import paths.
#
#   cargo build && tools/qmllint.sh   (CI runs this)
set -euo pipefail
cd "$(dirname "$0")/.."
modules=target/cxxqt/qml_modules
qml=$modules/dev/johnmerchant/perch/qml
[ -d "$qml" ] || { echo "No $qml: build Perch first." >&2; exit 1; }

args=(-I "$modules")
IFS=: read -ra dirs <<< "${QML_IMPORT_PATH:-}:${QML2_IMPORT_PATH:-}:${NIXPKGS_QT6_QML_IMPORT_PATH:-}"
for d in "${dirs[@]}"; do
    [ -n "$d" ] && args+=(-I "$d")
done

# The JSON report, since the text one can leave findings out.
report=$(mktemp)
trap 'rm -f "$report"' EXIT
lint() { # extra args, then files; prints each finding
    qmllint "${args[@]}" --json "$report" "$@" >/dev/null 2>&1 || true
    jq -r '.files[] | .filename as $f | .warnings[]
        | "\($f | sub(".*/qml/"; "qml/")):\(.line // 0):\(.column // 0): \(.message) [\(.id // .type)]"' "$report"
}

others=()
for f in "$qml"/*.qml; do
    [ "$(basename "$f")" = App.qml ] || others+=("$f")
done
# App.qml is the module's singleton, as its qmldir says, but qmllint looks
# for a qmldir beside the file (in qml/), finds none and warns that App is
# not one. That one category is off for that one file.
findings=$( { lint "${others[@]}"; lint --import disable "$qml/App.qml"; } )
if [ -n "$findings" ]; then
    echo "$findings"
    echo "qmllint: $(echo "$findings" | wc -l) finding(s)." >&2
    exit 1
fi
echo "qmllint: no findings."
