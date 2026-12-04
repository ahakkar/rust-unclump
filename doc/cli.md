# Command line

```text
unclump [--fix] [PATH ...]
```

- Without `--fix`, it checks the files and reports problems. With `--fix`, it inserts the missing blank lines in place.
- `PATH` is a file or a directory. Directories are searched recursively for `*.rs` files, skipping `target` and any directory whose name starts with `.`. A file named on the command line is checked whatever its extension. With no paths, it uses `.`.
- `--help` and `--version` print the usual text.

## Output

Check mode prints one line per location to stdout, sorted by path and then line number. Line numbers start at 1. The reported line is the one that needs a blank line above it. If more than one rule applies to the same line, it is reported once with all their names, in the order `blank-after-block`, `blank-before-block`, `blank-before-comment`.

```text
src/view.rs:21: missing blank line [blank-after-block, blank-before-comment]
src/view.rs:44: missing blank line [blank-after-block]
```

Fix mode prints one line for each file it changed:

```text
src/view.rs: inserted 8 blank lines
```

Warnings go to stderr, for example `src/view.rs:30: skipped block with syntax errors`. There is one warning for each line in `Report::skipped`, so one syntax error gives one warning, not one for every block around it. They don't change the exit code.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | check: no violations. fix: finished, whether or not anything changed |
| 1 | check: violations found |
| 2 | usage error, a file that can't be read or written, or the grammar failed to load |

If a file can't be read, the error is reported and the run continues with the other files. It then exits with code 2.

## Fix behaviour

- Collect the violation lines, remove duplicates, and insert an empty line above each one. Work from the bottom of the file up, so that each insertion leaves the earlier line numbers unchanged.
- The inserted line has no indentation. It uses `\r\n` if the file contains `\r\n`, and `\n` otherwise.
- Nothing else in the file changes. The file is written only if a line was inserted. The new content goes to a temporary file in the same directory, which then replaces the original, so an interrupted run never leaves a half-written file.
- An inserted line can't land inside a string or comment, because it always goes directly above the line where a sibling starts.
- `--fix` is idempotent: a second run changes nothing, and a check afterwards finds nothing.

## Code layout

- `src/lib.rs`: `check(source: &str) -> Result<Report, ParseError>` and `fix(source: &str) -> Result<Option<String>, ParseError>`, which returns `Ok(None)` when nothing changes. A `Report` has `violations: Vec<Violation>` and `skipped: Vec<usize>`, the 1-based lines of the skipped blocks that get a warning ([rules.md](rules.md#limitations)), sorted and without duplicates. Both return `Err` when the grammar fails to load, which `main.rs` turns into exit code 2. No I/O.
- `src/main.rs`: argument parsing, directory search, output and exit codes. It uses only `std`.

## Tests

Unit tests in `src/tests.rs`, the `tests` module of `lib.rs`, with the source as inline strings:

- each row of the "ends with a block" table in [rules.md](rules.md)
- each exemption, including trailing comments and single-line block statements
- for blank-before-block: each statement kind in the "ends with a block" table after a touching statement, the exemptions (first sibling, after a comment, after an `attribute_item`, single-line block statement), a trailing comment on the sibling before, which doesn't exempt, and two touching block statements, which give one violation with `blank-after-block` and `blank-before-block`
- a file with a syntax error
- CRLF line endings
- `fix` is idempotent, and `check` finds nothing after `fix`

The acceptance test is the `document_view` function. `check` must report exactly the eight lines listed in [rules.md](rules.md#example), and `fix` must insert exactly eight blank lines.
