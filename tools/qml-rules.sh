#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

status=0
forbid() {
    local why=$1 found=$2
    [ -z "$found" ] && return
    while read -r at; do echo "error: $at: $why"; done <<< "$found"
    status=1
}

forbid "cxx-qt names compiled QML by file name alone, so qml/ has no subdirectories" \
    "$(git ls-files -co --exclude-standard 'qml/*/*')"
forbid "applicationWindow() is untyped; use App.window" \
    "$(grep -nH -o 'applicationWindow()' qml/*.qml || true)"
forbid "without semicolons, a line that starts with ( calls the line before it; put the cast in a const" \
    "$(grep -nH -E '^[[:space:]]*\([^)]* as ' qml/*.qml || true)"

[ "$status" -eq 0 ] && echo "QML keeps its rules."
exit "$status"
