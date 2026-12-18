#!/usr/bin/env bash
# Keep logic out of QML: count the JavaScript in each qml/*.qml file and
# fail if any count goes above its budget in tools/qml-logic.budget.
# The budget only goes down: when a count drops, this fails until the budget
# is lowered with --update, so the logic cannot creep back. See docs/qml.md.
#
#   tools/qml-logic.sh            check (CI runs this)
#   tools/qml-logic.sh --update   write the current counts as the budget
set -euo pipefail
cd "$(dirname "$0")/.."
budget=tools/qml-logic.budget

# What counts, as grep -E patterns; "untyped" (functions without types on
# every parameter and the return) is counted in count(). Comments are
# stripped first.
kinds=(function arrow loop json untyped var)
declare -A pattern=(
    [function]='(^|[^.[:alnum:]_])function[[:space:]]*[[:alnum:]_]*[[:space:]]*\('
    [arrow]='=>'
    [loop]='(^|[^.[:alnum:]_])(for|while)[[:space:]]*\('
    [json]='JSON\.'
    [var]='(^|[[:space:]])property[[:space:]]+(var|variant)[[:space:]]'
)

strip_comments() {
    sed -E 's#^[[:space:]]*//.*##; s#[[:space:]]//[[:space:]].*##' "$1"
}

count() { # file kind
    if [ "$2" = untyped ]; then
        # Named functions missing a type on a parameter or on the return:
        # function name(a: int, b: string): string
        strip_comments "$1" | perl -ne '
            next unless /(?:^|[^.\w])function\s+\w+\s*\(([^)]*)\)\s*(:\s*[\w.<>]+)?/;
            my ($params, $ret) = ($1, $2);
            my $typed = defined $ret;
            for (split /,/, $params) { $typed = 0 if /\S/ && !/:/ }
            print "untyped\n" unless $typed;' | grep -c . || true
    else
        strip_comments "$1" | grep -c -E "${pattern[$2]}" || true
    fi
}

current() {
    for f in qml/*.qml; do
        for k in "${kinds[@]}"; do
            n=$(count "$f" "$k")
            if [ "$n" -gt 0 ]; then printf '%s %s %s\n' "$f" "$k" "$n"; fi
        done
    done
}

if [ "${1:-}" = --update ]; then
    { echo "# JavaScript left in QML, per file: tools/qml-logic.sh. Only lower these."
      current; } > "$budget"
    echo "Wrote $budget"
    exit 0
fi

status=0
# JavaScript files have no budget at all.
if js=$(grep -l -E '^[[:space:]]*import[[:space:]]+"[^"]+\.m?js"' qml/*.qml); then
    echo "error: QML imports a JavaScript file; put the logic in Rust instead: $js"
    status=1
fi
if compgen -G 'qml/*.js' > /dev/null || compgen -G 'qml/*.mjs' > /dev/null; then
    echo "error: JavaScript files in qml/; put the logic in Rust instead"
    status=1
fi

declare -A allowed=()
while read -r f k n; do
    case "$f" in ''|'#'*) continue ;; esac
    allowed["$f $k"]=$n
done < "$budget"

declare -A seen=()
while read -r f k n; do
    seen["$f $k"]=1
    max=${allowed["$f $k"]:-0}
    if [ "$n" -gt "$max" ]; then
        case $k in
            untyped) fix="Give each parameter and the return a type: function name(a: int): string" ;;
            var) fix="Give the property a type (int, string, list<...>, a component) in place of var" ;;
            *) fix="Move the logic into Rust" ;;
        esac
        echo "error: $f has $n $k (budget $max). $fix (docs/qml.md)."
        status=1
    elif [ "$n" -lt "$max" ]; then
        echo "error: $f has $n $k, under its budget of $max. Lower it: tools/qml-logic.sh --update"
        status=1
    fi
done < <(current)
for key in "${!allowed[@]}"; do
    if [ -z "${seen[$key]:-}" ]; then
        echo "error: ${key% *} has no ${key#* } left, under its budget of ${allowed[$key]}. Lower it: tools/qml-logic.sh --update"
        status=1
    fi
done

[ "$status" -eq 0 ] && echo "QML logic within budget."
exit "$status"
