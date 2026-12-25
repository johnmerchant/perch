#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

allowed='(README|CHANGELOG|SECURITY|CODE_OF_CONDUCT)\.md'

if found=$(git ls-files -co --exclude-standard | grep -i -E '\.(md|mdx|mkd|markdown)$' | grep -v -x -E "$allowed"); then
    while read -r f; do
        echo "error: $f is not one of $allowed. Put a rule in a check, an explanation in a name, and help in the app."
    done <<< "$found"
    exit 1
fi
echo "Only the core Markdown files."
