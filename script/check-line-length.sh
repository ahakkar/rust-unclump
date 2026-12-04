#!/usr/bin/env bash
# Fails on Rust lines longer than max_width in rustfmt.toml, including comments and
# strings, which rustfmt leaves alone. Length is counted in characters, not bytes.
# Checks the given files, or every tracked .rs file in src/.
# Run from the repository root.
set -euo pipefail

limit=$(grep -m1 -E '^max_width' rustfmt.toml | grep -oE '[0-9]+')
if (( $# )); then
    files=("$@")
else
    mapfile -t files < <(git ls-files 'src/*.rs')
fi
(( ${#files[@]} )) || exit 0

# Removing UTF-8 continuation bytes leaves one byte per character, in any awk.
LC_ALL=C awk -v max="$limit" '
    {
        line = $0
        gsub(/[\200-\277]/, "", line)
        if (length(line) > max) {
            printf "%s:%d: line is %d characters (max %d)\n",
                FILENAME, FNR, length(line), max
            bad = 1
        }
    }
    END { exit bad }' "${files[@]}"
