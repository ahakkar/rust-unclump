# unclump

unclump is a small command-line checker for Rust source.
It requires a blank line in two places where LLM-written code usually leaves one out:

1. after a statement that ends with a code block (`if`, `match`, `loop`, …);
2. before a comment that starts a new section of a block.

The rules are ports of StyleCop SA1513 and SA1515 (and Roslyn IDE2003) from C#.
They only look at where statements, blocks and comments are.
They never try to work out which lines belong together.

It is a standalone binary, so a project can use it without changing its own build.
The usual setup runs `--fix` from an agent hook and check mode in CI.

## Why a separate tool

rustfmt doesn't add blank lines, and its maintainers don't accept options based on guesswork.
Clippy keeps formatting rules out, and Rust has no stable API for outside lints (dylint needs a pinned nightly toolchain).
A standalone binary built on tree-sitter needs none of these.

## Non-goals

- General formatting.
  rustfmt does that, and unclump runs after it.
- Removing or moving lines.
  The only change it ever makes is inserting empty lines.
- Configuration.
  Version 1 has no options except the mode.

## Chapters

- [rules.md](rules.md): exact rule definitions, exemptions, limitations
- [cli.md](cli.md): command line, output, exit codes, fix behaviour, code layout, tests
- [dependencies.md](dependencies.md): crates and tools needed to build and run it
- [usage.md](usage.md): installing it, the agent hook, the pre-commit hook, CI
- [release.md](release.md): publishing a version on crates.io and tagging it
