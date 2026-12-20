#!/usr/bin/env bash
# The people the About page credits, from git: data/contributors.json.
#
#   tools/contributors.sh           write it from the history
#   tools/contributors.sh --check   fail if the history has someone it lacks
#
# Everyone who authored a commit, in the order of their first, under the
# name git knows them by (.mailmap merges identities). The first is the
# author; the rest are contributors. Bots and AI tools are never credited:
# no name or address with "[bot]", dependabot, renovate, github-actions,
# Claude or Anthropic in it, and Co-Authored-By trailers are not read at
# all. Email addresses are never written. A person's GitHub username is
# kept from the file as it was (add new ones by hand: see
# `gh api repos/johnmerchant/perch/commits --jq '.[].author.login'`).
#
# A shallow clone cannot see every author: --check says so and passes.
set -euo pipefail
cd "$(dirname "$0")/.."
file=data/contributors.json

if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
    echo "contributors: a shallow clone has only part of the history; not checked (fetch it whole to check)"
    exit 0
fi

# name<TAB>email, one line per commit, oldest first.
authors() {
    git log --reverse --use-mailmap --format='%aN%x09%aE' HEAD
}

generate() {
    authors | python3 -c '
import json, re, sys
path = sys.argv[1]
try:
    with open(path) as f:
        old = json.load(f)
    known = {p["name"]: p.get("github", "") for p in [old["author"], *old["contributors"]]}
except (OSError, ValueError, KeyError):
    known = {}
excluded = re.compile(r"\[bot\]|dependabot|renovate|github-actions|claude|anthropic", re.I)
seen = []
for line in sys.stdin:
    name, _, email = line.rstrip("\n").partition("\t")
    name = name.strip()
    if not name or excluded.search(name) or excluded.search(email) or name in seen:
        continue
    seen.append(name)
people = [{"name": n, "github": known.get(n, "")} for n in seen]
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
