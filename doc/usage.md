# Usage

## Install

Build it once and install the binary into `~/.cargo/bin`:

```sh
cargo install --path path/to/unclump
```

Other projects don't add it as a dependency. They only call the binary.

## By hand

```sh
unclump src/          # report
unclump --fix src/    # insert the missing blank lines
```

Run it after `cargo fmt`. rustfmt keeps single blank lines inside blocks, so it won't remove the lines unclump inserts.

To leave files out, pass only the files you want, for example by filtering `git ls-files`. There is no configuration file.

## Claude Code hook

The hook runs `--fix` on every `.rs` file the agent writes or edits, so the model never has to follow the rule itself. To cover every project on the machine, put it in `~/.claude/settings.json`. To share it through a project's repository, put it in that project's `.claude/settings.json`.

```json
{
  "hooks": {
    "PostToolUse": [
      {
        "matcher": "Edit|MultiEdit|Write",
        "hooks": [
          {
            "type": "command",
            "command": "f=$(jq -r '.tool_input.file_path // empty'); case \"$f\" in *.rs) unclump --fix \"$f\" ;; esac"
          }
        ]
      }
    ]
  }
}
```

The hook receives the tool call as JSON on stdin, and `jq` reads the file path from it.

If the same hook also runs rustfmt, run rustfmt first: `rustfmt --edition 2024 "$f" && unclump --fix "$f"`.

Stricter alternative: report the problems and have the model fix them. When a PostToolUse hook exits with code 2, Claude Code shows its stderr to the model:

```sh
unclump "$f" >&2 || exit 2
```

This costs an extra model turn whenever a violation turns up, so `--fix` is the recommended setup.

## CI

Check mode fails the build when blank lines are missing. As a GitHub Actions step:

```yaml
- name: Check blank lines
  run: |
    cargo install --locked --git <unclump-repo-url>
    unclump $(git ls-files '*.rs')
```

`git ls-files` limits the check to tracked files, which leaves out ignored and generated code.
