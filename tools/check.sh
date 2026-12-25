#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit

failed=0
for rule in no-agent-files markdown-files readme-length no-comments one-bridge qml-logic qml-rules versions-agree; do
    "tools/$rule.sh" || failed=1
done
exit "$failed"
