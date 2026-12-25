#!/usr/bin/env bash
set -euo pipefail
cd "${1:-$(dirname "$0")/..}"

too_many_lines_alike=8
failed=0
fault() { echo "error: $1" >&2; failed=1; }

files=$(git ls-files -co --exclude-standard 'src/*.rs' | sort)

while read -r name where; do
    [ "$(wc -w <<< "$where")" -gt 1 ] || continue
    fault "$name is bound in ${where% }. Keep one, and name it from the others."
done < <(awk '
    /#\[cxx_name/ { split($0, q, "\""); called = q[2]; next }
    /^[ \t]*type [A-Za-z]+;/ { name = called; if (name == "") { name = $2; sub(/;/, "", name) }
                              print name, FILENAME }
    !/^[ \t]*(\/\/|#\[)/ { called = "" }' $files | sort -u \
    | awk '{ at[$1] = at[$1] $2 " " } END { for (n in at) print n, at[n] }' | sort)

bus='dbus::channel::.*Channel|Channel::get_private|Connection::new_(session|system)|"org\.freedesktop\.DBus"|dbus::blocking'
while IFS=: read -r file _; do
    [ "$file" = src/bus.rs ] || fault "$file speaks D-Bus itself. Use src/bus.rs, and add there what it lacks."
done < <(grep -l -E "$bus" $files || true)

while read -r first second count; do
    fault "$first and $second have $count lines alike. Share them."
done < <(awk -v n="$too_many_lines_alike" '
    function nothing_to_share(line) {
        return line == "" || line ~ /^\/\// || line ~ /^[\])},;(]+$/ || line ~ /^(pub )?use / ||
            line ~ /^#!?\[/ || line ~ /^(mut )?[a-z_]+(: [&A-Z][^=]*)?,$/ || line ~ /^(include!|type |clippy::|unsafe_code|extern |unsafe extern|impl cxx_qt::)/
    }
    FNR == 1 { tests = 0; held = 0; skip = 0 }
    /^#\[cfg\(test\)\]/ { tests = 1 }
    tests { next }
    {
        line = $0; gsub(/^[ \t]+|[ \t]+$/, "", line)
        if (nothing_to_share(line)) next
        held++
        text[held % n] = line; at[held % n] = FNR
        if (held < n) next
        key = ""
        for (i = held - n + 1; i <= held; i++) key = key text[i % n] "\n"
        start = at[(held - n + 1) % n]
        if (key in seen) {
            split(seen[key], was, ":")
            pair = was[1] " " FILENAME
            carries_on_the_run = pair == run && held == runheld + 1
            if (carries_on_the_run) { len++ }
            else { if (run) print from, to, len; from = seen[key]; to = FILENAME ":" start; len = n }
            run = pair; runheld = held
        } else seen[key] = FILENAME ":" start
    }
    END { if (run) print from, to, len }' $files)

[ "$failed" = 0 ] && echo "One bridge to each thing."
exit "$failed"
