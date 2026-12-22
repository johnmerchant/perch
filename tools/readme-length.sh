#!/usr/bin/env bash
# Keep README.md to about two minutes' reading (at 250 words a minute). The
# details belong in docs/.
#
#   tools/readme-length.sh        (CI runs this)
set -euo pipefail
cd "$(dirname "$0")/.."

limit=500
# HTML tags and link targets are not read.
words=$(sed -E 's/<[^>]*>//g; s/\]\([^)]*\)/]/g' README.md | wc -w)
if (( words > limit )); then
    echo "error: README.md has $words words; the limit is $limit (about two minutes' reading). Move details to docs/." >&2
    exit 1
fi
echo "README.md: $words of $limit words."
