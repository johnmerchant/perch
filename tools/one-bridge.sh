#!/usr/bin/env bash
# One bridge to each thing outside Perch, used by whoever needs it, in place
# of a copy in every feature:
#
# - a Qt header is included in one file's cxx-qt bridge. Another bridge that
#   needs the type names it: `type QWindow = crate::native::ffi::QWindow;`
# - D-Bus is spoken in src/bus.rs alone: connections, calls, names, waiting;
# - no run of LINES lines of Rust is in two places (tests, imports and
#   attributes aside).
#
#   tools/one-bridge.sh [DIR]     (CI runs this; DIR is another checkout)
set -euo pipefail
cd "${1:-$(dirname "$0")/..}"

LINES_ALIKE=8
failed=0
fault() { echo "error: $1" >&2; failed=1; }

files=$(git ls-files -co --exclude-standard 'src/*.rs' | sort)

while read -r header where; do
    [ "$(wc -w <<< "$where")" -gt 1 ] || continue
    fault "$header is bound in ${where% }. Keep one, and name its types from the others."
done < <(grep -o 'include!(<Qt[A-Za-z]*/[A-Za-z]*>)' $files \
    | sed -E 's/^([^:]*):include!\(<(.*)>\)$/\2 \1/' | sort -u \
    | awk '{ at[$1] = at[$1] $2 " " } END { for (h in at) print h, at[h] }' | sort)

bus='Channel::get_private|Connection::new_(session|system)|"org\.freedesktop\.DBus"|dbus::blocking'
while IFS=: read -r file _; do
    [ "$file" = src/bus.rs ] || fault "$file speaks D-Bus itself. Use src/bus.rs, and add there what it lacks."
done < <(grep -l -E "$bus" $files || true)

# Windows of lines, trimmed, seen before in another place.
while read -r first second count; do
    fault "$first and $second have $count lines alike. Share them."
done < <(awk -v n="$LINES_ALIKE" '
    FNR == 1 { tests = 0; held = 0; skip = 0 }
    /^#\[cfg\(test\)\]/ { tests = 1 }
    tests { next }
    {
        line = $0; gsub(/^[ \t]+|[ \t]+$/, "", line)
        # Nothing to share: blank, comments, closing brackets, imports,
        # attributes and the parts every bridge must spell out.
        if (line == "" || line ~ /^\/\// || line ~ /^[\])},;(]+$/ || line ~ /^(pub )?use / ||
            line ~ /^#!?\[/ || line ~ /^(include!|type |clippy::|unsafe_code|extern |unsafe extern|impl cxx_qt::)/)
            next
        held++
        text[held % n] = line; at[held % n] = FNR
        if (held < n) next
        key = ""
        for (i = held - n + 1; i <= held; i++) key = key text[i % n] "\n"
        start = at[(held - n + 1) % n]
        if (key in seen) {
            split(seen[key], was, ":")
            pair = was[1] " " FILENAME
            # Carry on a run rather than report it line by line.
            if (pair == run && held == runheld + 1) { len++ }
            else { if (run) print from, to, len; from = seen[key]; to = FILENAME ":" start; len = n }
            run = pair; runheld = held
        } else seen[key] = FILENAME ":" start
    }
    END { if (run) print from, to, len }' $files)

[ "$failed" = 0 ] && echo "One bridge to each thing."
exit "$failed"
