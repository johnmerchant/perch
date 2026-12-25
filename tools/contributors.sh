#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
file=data/contributors.json

if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
    echo "contributors: a shallow clone has only part of the history; not checked (fetch it whole to check)"
    exit 0
fi

names_and_emails_oldest_first() {
    git log --reverse --use-mailmap --format='%aN%x09%aE' HEAD
}

generate() {
    names_and_emails_oldest_first | python3 -c '
import json, re, sys
path = sys.argv[1]
try:
    with open(path) as f:
        old = json.load(f)
    usernames_added_by_hand = {p["name"]: p.get("github", "") for p in [old["author"], *old["contributors"]]}
except (OSError, ValueError, KeyError):
    usernames_added_by_hand = {}
bots_and_ai_tools = re.compile(r"\[bot\]|dependabot|renovate|github-actions|claude|anthropic", re.I)
seen = []
for line in sys.stdin:
    name, _, email = line.rstrip("\n").partition("\t")
    name = name.strip()
    if not name or bots_and_ai_tools.search(name) or bots_and_ai_tools.search(email) or name in seen:
        continue
    seen.append(name)
people = [{"name": n, "github": usernames_added_by_hand.get(n, "")} for n in seen]
print(json.dumps({"author": people[0], "contributors": people[1:]}, indent=2, ensure_ascii=False))
' "$file"
}

if [ "${1:-}" = --check ]; then
    if ! diff -u "$file" <(generate); then
        echo "contributors: $file is out of date with git; run tools/contributors.sh" >&2
        exit 1
    fi
    echo "contributors: up to date"
else
    generate > "$file.new"
    mv "$file.new" "$file"
    echo "Wrote $file"
fi
