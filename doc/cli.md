# Command line

```text
unclump [--fix] [PATH ...]
```

- Without `--fix`, it checks the files and reports problems.
  With `--fix`, it inserts the missing blank lines in place.
- `PATH` is a file or a directory.
  Directories are searched recursively for `*.rs` files, skipping `target`, any directory whose name starts with `.`, and symbolic links.
  A link to a directory isn't followed, so a link loop can't make the search run forever, and a link to a file is skipped, so that `--fix` on a directory can't change a file outside it.
  A file named on the command line is checked whatever its extension, and a symbolic link named there is followed: its target is checked and fixed.
  With no paths, it uses `.`.
- `--` ends the options, so that a path that starts with `-` isn't read as one.
- `--help` and `--version` print the usual text.

## Output

Check mode prints one line per location to stdout, sorted by path and then line number.
Line numbers start at 1.
The reported line is the one that needs a blank line above it.
If more than one rule applies to the same line, it is reported once with all their names, in the order `blank-after-block`, `blank-before-block`, `blank-before-comment`.

```text
src/view.rs:21: missing blank line [blank-after-block, blank-before-comment]
src/view.rs:44: missing blank line [blank-after-block]
```

Fix mode prints one line for each file it changed:

```text
src/view.rs: inserted 8 blank lines
```

Control characters in file names, such as a newline or the escape character, are printed as Rust escapes (`\n`, `\u{1b}`) in all output, stdout and stderr, so a file name can't move the cursor or change the terminal.

Warnings go to stderr, for example `src/view.rs:30: skipped block with syntax errors`.
There is one warning for each line in `Report::skipped`, so one syntax error gives one warning, not one for every block around it.
They don't change the exit code.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | check: no violations. fix: finished, whether or not anything changed |
| 1 | check: violations found |
| 2 | usage error, a file that can't be read or written, or the grammar failed to load |

If a file can't be read, or `--fix` refuses to write it ([Fix behaviour](#fix-behaviour)), the error is reported and the run continues with the other files.
It then exits with code 2.

## Fix behaviour

- Collect the violation lines, remove duplicates, and insert an empty line above each one.
  Work from the bottom of the file up, so that each insertion leaves the earlier line numbers unchanged.
- The inserted line has no indentation.
  It uses `\r\n` if the file contains `\r\n`, and `\n` otherwise.
- Nothing else in the file changes.
  The file is written only if a line was inserted.
  The new content goes to a temporary file in the same directory, which then replaces the original, so an interrupted run never leaves a half-written file.
- An inserted line can't land inside a string or comment, because it always goes directly above a line that starts with a sibling, with only indentation before it ([rules.md](rules.md#terms), Touching).
- `--fix` is idempotent: a second run changes nothing, and a check afterwards finds nothing.

### Safe write

- The path is resolved once, following symbolic links, before the file is read.
  The file is read and replaced through that resolved path, so a symbolic link stays a link and its target gets the new content.
- On Unix the temporary file is created with mode `0600`, so others can't read the content while it is written.
  It gets the original's permissions only after the content is written.
- Just before the temporary file replaces the original, the resolved path is checked without following links: its device, inode, size and modification time must still match the file that was read.
  If they don't, someone changed or replaced the file during the run, for example an editor saved it or it was swapped for a symbolic link.
  The file is left as it is and reported as `file changed during the run`.
  The check makes the window small, but `std` has no way to close it completely.
- These files are refused, reported as an error and left as they are:
  - a read-only file
  - on Unix, a file owned by another user, because the new file would belong to the user running `--fix` and the owner might not be able to write it any more
  - on Unix, a file with more than one hard link, because the new file would only replace one of its names
  - a file that isn't valid UTF-8, which can't be read in the first place

## Code layout

- `src/lib.rs`: `check(source: &str) -> Result<Report, ParseError>` and `fix(source: &str) -> Result<Option<String>, ParseError>`, which returns `Ok(None)` when nothing changes.
  A `Report` has `violations: Vec<Violation>` and `skipped: Vec<usize>`, the 1-based lines of the skipped blocks that get a warning ([rules.md](rules.md#limitations)), sorted and without duplicates.
  Both return `Err` when the grammar fails to load, which `main.rs` turns into exit code 2.
  No I/O.
  The library exists for the binary and the tests, and isn't a stable API: the supported interface is the `unclump` command.
  The crate doc comment says so, every `pub` item has `#[doc(hidden)]`, and any release may change them.
  Without this, semver would apply to the library once the crate is on crates.io, and adding a `Rule` variant or updating `tree-sitter`, whose `Tree` type `parse` returns, would each be a breaking change.
- `src/main.rs`: argument parsing, directory search, output, exit codes and the safe write.
  It uses only `std`.
  Its unit tests are in `src/main/tests.rs`.

## Tests

Unit tests in `src/tests.rs`, the `tests` module of `lib.rs`, with the source as inline strings:

- each row of the "ends with a block" table in [rules.md](rules.md)
- each exemption, including trailing comments and single-line block statements
- a multi-line trailing comment: a sibling that starts on its last row isn't touching, and `fix` changes nothing, and a sibling on the row after it is touching
- for blank-before-block: each statement kind in the "ends with a block" table after a touching statement, the exemptions (first sibling, after a comment, after an `attribute_item`, single-line block statement), a trailing comment on the sibling before, which doesn't exempt, and two touching block statements, which give one violation with `blank-after-block` and `blank-before-block`
- a file with a syntax error
- CRLF line endings
- `fix` is idempotent, and `check` finds nothing after `fix`

Unit tests in `src/main/tests.rs`, the `tests` module of `main.rs`, on Unix, with files in a temporary directory:

- the directory search skips symbolic links to files and directories, and a symbolic link named on the command line is checked and fixed through its target
- `--fix` refuses a file that changed between the read and the write, a file replaced with a symbolic link in that time, and a file with more than one hard link, and leaves each as it is
- the temporary file is created with mode `0600`, and the fixed file keeps the original's permissions
- control characters in file names are escaped

A file owned by another user can't be made without root, so that refusal has no test.

The acceptance test is the `document_view` function.
`check` must report exactly the eight lines listed in [rules.md](rules.md#example), and `fix` must insert exactly eight blank lines.
