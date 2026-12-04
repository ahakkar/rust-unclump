#!/usr/bin/env bash
# Runs the tests with cargo-llvm-cov and fails if line coverage of src/ is under 90 %.
# src/main.rs (argument parsing, file I/O, output) is left out.
# Branch coverage is not measured for now, because it needs nightly Rust.
# Extra arguments go to cargo llvm-cov, for example --html for a report in
# target/llvm-cov/html/.
# Run from the repository root.
set -euo pipefail

cargo llvm-cov \
    --ignore-filename-regex '(^|/)src/main\.rs$' \
    --fail-under-lines 90 \
    "$@"
