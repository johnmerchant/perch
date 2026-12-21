#!/usr/bin/env bash
# Keep instruction files for coding agents out of the repository, in any
# directory and any case. A rule worth having is one that a test, a lint or CI
# checks, for everyone.
#
#   tools/no-agent-files.sh       (CI runs this)
set -euo pipefail
cd "$(dirname "$0")/.."

names='claude\.md|claude\.local\.md|agents\.md|gemini\.md|\.cursorrules|\.windsurfrules|\.clinerules|copilot-instructions\.md'

tracked=$(git ls-files)
# A name can also be a directory's (.clinerules/).
if found=$(grep -i -E "(^|/)($names)(/|$)" <<< "$tracked"); then
    while read -r f; do
        echo "error: $f is an agent instruction file. Put its rules in tests, lints or CI instead."
    done <<< "$found"
    exit 1
fi
echo "No agent instruction files."
