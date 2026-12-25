#!/usr/bin/env bash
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

report=$(mktemp)
trap 'rm -f "$report"' EXIT
lint() {
    qmllint "${args[@]}" --json "$report" "$@" >/dev/null 2>&1 || true
    jq -r '.files[] | .filename as $f | .warnings[]
        | "\($f | sub(".*/qml/"; "qml/")):\(.line // 0):\(.column // 0): \(.message) [\(.id // .type)]"' "$report"
}

others=()
for f in "$qml"/*.qml; do
    [ "$(basename "$f")" = App.qml ] || others+=("$f")
done
qmllint_misses_the_qmldir_that_makes_app_a_singleton=(--import disable)
findings=$( { lint "${others[@]}"; lint "${qmllint_misses_the_qmldir_that_makes_app_a_singleton[@]}" "$qml/App.qml"; } )
if [ -n "$findings" ]; then
    echo "$findings"
    echo "qmllint: $(echo "$findings" | wc -l) finding(s)." >&2
    exit 1
fi
echo "qmllint: no findings."
