#!/usr/bin/env bash
# PostToolUse hook: formats a Rust file with rustfmt after Claude Code edits it, then
# reports rustfmt errors and lines in src/ over the limit back to Claude (exit 2).
# Works in worktrees too: the checks run from the edited file's own checkout.
set -euo pipefail

file=$(python3 -I -c \
    'import json, sys; print(json.load(sys.stdin).get("tool_input", {}).get("file_path", ""))')
[[ "$file" == *.rs && -f "$file" ]] || exit 0

if ! output=$(rustfmt "$file" 2>&1); then
    echo "$output" >&2
    exit 2
fi

root=$(git -C "$(dirname "$file")" rev-parse --show-toplevel)
relative=${file#"$root"/}
[[ "$relative" == src/* ]] || exit 0

cd "$root"
if ! output=$(script/check-line-length.sh "$relative"); then
    echo "$output" >&2
    exit 2
fi
