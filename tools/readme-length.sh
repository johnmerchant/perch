#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

minutes_to_read=2
words_a_minute=250
limit=$(( minutes_to_read * words_a_minute ))

without_html_tags='s/<[^>]*>//g'
without_link_targets='s/\]\([^)]*\)/]/g'
words=$(sed -E "$without_html_tags; $without_link_targets" README.md | wc -w | tr -d ' ')
if (( words > limit )); then
    echo "error: README.md has $words words; the limit is $limit ($minutes_to_read minutes' reading). Say less, or say it in the app." >&2
    exit 1
fi
echo "README.md: $words of $limit words."
