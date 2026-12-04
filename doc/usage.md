# Usage

## Install

Build it once and install the binary into `~/.cargo/bin` from crates.io:

```sh
cargo install --locked unclump
```

To install a version that isn't on crates.io yet, build it straight from the repository:

```sh
cargo install --locked --git https://github.com/ahakkar/rust-unclump
```

or from a local clone:

```sh
cargo install --locked --path path/to/rust-unclump
```

`--locked` builds with the crate versions in `Cargo.lock`.
Building needs stable Rust and a C compiler ([dependencies.md](dependencies.md#build-requirements)).

Other projects don't add it as a dependency.
They only call the binary.

## By hand

```sh
unclump src/          # report
unclump --fix src/    # insert the missing blank lines
```

Run it after `cargo fmt`.
rustfmt keeps single blank lines inside blocks, so it won't remove the lines unclump inserts.

To leave files out, pass only the files you want, for example by filtering `git ls-files`.
There is no configuration file.

## Claude Code hook

The hook runs `--fix` on every `.rs` file the agent writes or edits, so the model never has to follow the rule itself.
It rewrites the files without asking, so keep the project under version control.
To cover every project on the machine, put it in `~/.claude/settings.json`.
To share it through a project's repository, put it in that project's `.claude/settings.json`.

```json
{
  "hooks": {
    "PostToolUse": [
      {
        "matcher": "Edit|MultiEdit|Write",
        "hooks": [
          {
            "type": "command",
            "command": "f=$(jq -r '.tool_input.file_path // empty'); case \"$f\" in *.rs) unclump --fix -- \"$f\" ;; esac"
          }
        ]
      }
    ]
  }
}
```

The hook receives the tool call as JSON on stdin, and `jq` reads the file path from it.
`--` ends the options, so that a path that starts with `-` isn't read as one.

If the same hook also runs rustfmt, run rustfmt first: `rustfmt --edition 2024 "$f" && unclump --fix -- "$f"`.

Stricter alternative: report the problems and have the model fix them.
When a PostToolUse hook exits with code 2, Claude Code shows its stderr to the model:

```sh
unclump -- "$f" >&2 || exit 2
```

This costs an extra model turn whenever a violation turns up, so `--fix` is the recommended setup.

## Git pre-commit hook

This hook fails the commit when a staged `.rs` file is missing blank lines.
Save it as `.git/hooks/pre-commit` and make it executable (`chmod +x .git/hooks/pre-commit`).
If the project sets `core.hooksPath`, git runs the `pre-commit` script in that folder instead, so add the check there.

```bash
#!/usr/bin/env bash
# Fails the commit when a staged .rs file is missing blank lines.
set -euo pipefail

mapfile -d '' files < <(git diff --cached --name-only --diff-filter=ACMR -z -- '*.rs')
(( ${#files[@]} )) || exit 0

if ! unclump -- "${files[@]}"; then
    echo "Run 'unclump --fix' on these files and stage them again." >&2
    exit 1
fi
```

The hook checks the files as they are in the working tree, not the staged copies.
After `unclump --fix`, stage the files again with `git add` before committing.

## CI

Check mode fails the build when blank lines are missing.
As a GitHub Actions step:

```yaml
- name: Check blank lines
  run: |
    cargo install --locked unclump
    git ls-files -z '*.rs' | xargs -0 --no-run-if-empty unclump
```

`git ls-files` limits the check to tracked files, which leaves out ignored and generated code.
`-z` with `xargs -0` keeps file names with spaces in one piece, and `--no-run-if-empty` skips the check when there are no `.rs` files instead of checking the whole directory.
If `xargs` splits a long list over several runs, the step still fails when any of them finds a violation.
