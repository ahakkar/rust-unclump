# Dependencies

The project owner adds every crate.
The implementation uses only the crates listed here.

## Crates

| Crate | Version | Purpose |
|---|---|---|
| `tree-sitter` | 0.27 | Parser runtime. It produces the syntax tree, keeping comments and row positions. |
| `tree-sitter-rust` | 0.24 | Rust grammar. Load it with `parser.set_language(&tree_sitter_rust::LANGUAGE.into())`. |

These were the latest versions on crates.io in December 2026.
`tree-sitter-rust` depends on `tree-sitter-language`, not on `tree-sitter`, so the two version numbers don't need to match.
`set_language` checks the grammar's ABI version when the program runs and returns an error if the runtime can't load it.
unclump treats that error as fatal (exit code 2).

Nothing else is needed.
Argument parsing, directory search and file writing use `std`, and the tests use the built-in test harness.

Candidates if the tool grows (not part of version 1):

- `ignore`, for directory search that respects `.gitignore`
- `clap`, if the command line gets more options

## Build requirements

- Stable Rust, edition 2024.
  No nightly toolchain and no cargo plugin.
- A C compiler.
  Both crates use the `cc` crate in their build scripts to compile bundled C code.

## Tools used with it

- `jq`: the Claude Code hook uses it to read the edited file's path from the hook's JSON input.
  See [usage.md](usage.md).
- rustfmt: runs before unclump.
  unclump doesn't call it.
- rumdl (MIT licence): checks the Markdown in `doc/` with the settings in `.rumdl.toml`, one sentence per line.
  The version is pinned in CI.
  Only the spec uses it, not unclump.

## Upgrading the grammar

The rules rely on the node kinds listed in [rules.md](rules.md#implementation-notes).
After upgrading `tree-sitter-rust`, run the tests before using the new version.
