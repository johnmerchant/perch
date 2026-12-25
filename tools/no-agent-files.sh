#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

files='claude(\.local)?\.md|agents?(\.override)?\.md|gemini\.md|skill\.md|copilot-instructions\.md|[^/]*\.mdc|[^/]*\.instructions\.md'
files_or_directories='\.(cursor|windsurf|cline|roo)rules|\.(claude|cursor|codex|gemini|agents|windsurf|opencode)'

if found=$(git ls-files -co --exclude-standard | grep -i -E "(^|/)(($files)$|($files_or_directories)(/|$))"); then
    while read -r f; do
        echo "error: $f instructs coding agents. Put its rules in tests, lints or CI, which hold for everyone."
    done <<< "$found"
    exit 1
fi
echo "No agent instruction files."
