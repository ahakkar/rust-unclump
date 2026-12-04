# rust-unclump

LLM's I've been using like to produce Rust code consisting of dense blocks without empty lines. There seems to be no style rule to enforce more empty lines, so this program is made to alleviate that - add more empty lines to Rust source code.

unclump is a command-line checker for Rust source. It requires blank lines around multi-line statements that end with a block (`if`, `for`, `match`, `loop`, …) and before comments that start a new section of a block. With `--fix` it inserts the missing ones.

unclump runs after `cargo fmt`, and the only change it ever makes is inserting empty lines.

## Example

```rust
fn total(items: &[i32]) -> i32 {
    let mut sum = 0;
    for item in items {
        sum += item;
    }
    // Negative totals count as zero.
    if sum < 0 {
        sum = 0;
    }
    sum
}
```

```text
$ unclump src/
src/main.rs:3: missing blank line [blank-before-block]
src/main.rs:6: missing blank line [blank-after-block, blank-before-comment]
src/main.rs:10: missing blank line [blank-after-block]
$ unclump --fix src/
src/main.rs: inserted 3 blank lines
```

```rust
fn total(items: &[i32]) -> i32 {
    let mut sum = 0;

    for item in items {
        sum += item;
    }

    // Negative totals count as zero.
    if sum < 0 {
        sum = 0;
    }

    sum
}
```

The `if` needs no blank line above it, because the comment above it describes it. Statements that fit on one line, such as `let x = if a { 1 } else { 2 };`, don't count. [doc/rules.md](doc/rules.md) has the exact rules and exemptions.

## Install

It needs stable Rust and a C compiler. Install the binary into `~/.cargo/bin` from crates.io:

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

## Usage

```sh
cargo fmt
unclump               # check the .rs files under the current directory
unclump src/ tests/   # check these files and directories
unclump --fix src/    # insert the missing blank lines
```

Run it after `cargo fmt`. rustfmt keeps single blank lines inside blocks, so it won't remove the lines unclump inserts. Directories are searched for `*.rs` files, skipping `target`, hidden directories and symbolic links. A symbolic link named on the command line is followed.

`--fix` replaces each file in one step, so an interrupted run never leaves a half-written file. It refuses a file that is read-only, changed during the run, owned by another user or has more than one hard link.

| Exit code | Meaning |
|---|---|
| 0 | no violations, or `--fix` finished |
| 1 | violations found |
| 2 | usage error, a file that can't be read or written, or the grammar failed to load |

## Setup

[doc/usage.md](doc/usage.md) shows how to run it automatically:

- a Claude Code hook that runs `--fix` on every `.rs` file the agent writes or edits
- a git pre-commit hook that fails the commit on violations
- a CI step that fails the build on violations

The full specification is in [doc/](doc/README.md).

## Disclaimer

unclump is written almost entirely by an AI coding agent, with little human review. It comes with no warranty of any kind; see [LICENSE](LICENSE). `--fix` rewrites files in place: run it only on files under version control, and review the diff before you commit.

## License

MIT, see [LICENSE](LICENSE).
