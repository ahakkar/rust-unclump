//! Command line for unclump: argument parsing, directory search, output and exit codes
//! (`doc/cli.md`). Uses only `std`.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};

use unclump::ParseError;

/// Exit codes (`doc/cli.md` › Exit codes).
const EXIT_OK: u8 = 0;
const EXIT_VIOLATIONS: u8 = 1;
const EXIT_ERROR: u8 = 2;

const USAGE: &str = "Usage: unclump [--fix] [PATH ...]";

const HELP: &str = "\
Usage: unclump [--fix] [PATH ...]

Checks that Rust source has blank lines in these places, and with --fix inserts
the missing ones:

  blank-after-block     after a multi-line statement that ends with a block,
                        unless it is the last one in its block
  blank-before-block    before a multi-line statement that ends with a block,
                        unless it is the first one in its block or follows a
                        comment or an attribute
  blank-before-comment  before a comment, unless it is the first one in its
                        block, follows another comment or is a trailing comment

Arguments:
  [PATH ...]  Files or directories to check, `.` if none are given. Directories
              are searched for *.rs files, skipping `target` and directories
              whose name starts with `.`. A file given here is checked whatever
              its extension.

Options:
  --fix       Insert the missing blank lines in place
  --help      Print this help
  --version   Print the version

Exit codes: 0 no violations, or --fix finished; 1 violations found; 2 usage
error, a file that can't be read or written, or the grammar failed to load.
";

enum Command {
    Help,
    Version,
    Run { fix: bool, paths: Vec<PathBuf> },
}

fn main() -> ExitCode {
    let mut stdout = io::stdout().lock();
    let code = match parse_args(env::args_os().skip(1)) {
        Ok(Command::Help) => stdout.write_all(HELP.as_bytes()).map(|()| EXIT_OK),
        Ok(Command::Version) => {
            writeln!(stdout, "unclump {}", env!("CARGO_PKG_VERSION")).map(|()| EXIT_OK)
        }
        Ok(Command::Run { fix, paths }) => run(fix, &paths, &mut stdout),
        Err(message) => {
            eprintln!(
                "unclump: {message}\n{USAGE}\nTry 'unclump --help' for more information."
            );
            Ok(EXIT_ERROR)
        }
    };
    match code.and_then(|code| stdout.flush().map(|()| code)) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("unclump: can't write to stdout: {error}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// Parses the arguments after the program name. `Err` is a usage error.
fn parse_args(args: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let mut fix = false;
    let mut paths = Vec::new();
    let mut options_done = false;
    for arg in args {
        if options_done || !arg.as_encoded_bytes().starts_with(b"-") {
            paths.push(PathBuf::from(arg));
            continue;
        }
        match arg.to_str() {
            Some("--fix") => fix = true,
            Some("--help") => return Ok(Command::Help),
            Some("--version") => return Ok(Command::Version),
            // The usual end of options, so that a path can start with `-`.
            Some("--") => options_done = true,
            _ => return Err(format!("unknown option '{}'", arg.to_string_lossy())),
        }
    }
    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }
    Ok(Command::Run { fix, paths })
}

/// Checks or fixes the files under `paths` and returns the exit code. `Err` is only for
/// output that can't be written to `out`.
fn run(fix: bool, paths: &[PathBuf], out: &mut impl Write) -> io::Result<u8> {
    let mut failed = false;
    let mut files = Vec::new();
    for path in paths {
        failed |= !collect(path, &mut files);
    }
    // Output is sorted by path, then line (`doc/cli.md` › Output).
    files.sort();
    files.dedup();

    let mut found = false;
    for file in &files {
        let source = match fs::read_to_string(file) {
            Ok(source) => source,
            Err(error) => {
                report_error(file, &error);
                failed = true;
                continue;
            }
        };
        let report = match unclump::check(&source) {
            Ok(report) => report,
            Err(error) => return Ok(grammar_failed(&error)),
        };
        for line in &report.skipped {
            eprintln!(
                "{}:{line}: skipped block with syntax errors",
                file.display()
            );
        }
        if report.violations.is_empty() {
            continue;
        }

        if !fix {
            found = true;
            for violation in &report.violations {
                let rules: Vec<&str> =
                    violation.rules.iter().map(|rule| rule.name()).collect();
                writeln!(
                    out,
                    "{}:{}: missing blank line [{}]",
                    file.display(),
                    violation.line,
                    rules.join(", ")
                )?;
            }
            continue;
        }

        let fixed = match unclump::fix(&source) {
            Ok(Some(fixed)) => fixed,
            Ok(None) => continue,
            Err(error) => return Ok(grammar_failed(&error)),
        };
        if let Err(error) = write_atomically(file, &fixed) {
            report_error(file, &error);
            failed = true;
            continue;
        }
        // `fix` inserts one line for each violation, as violations are one per line.
        let count = report.violations.len();
        let plural = if count == 1 { "" } else { "s" };
        writeln!(
            out,
            "{}: inserted {count} blank line{plural}",
            file.display()
        )?;
    }

    Ok(if failed {
        EXIT_ERROR
    } else if found {
        EXIT_VIOLATIONS
    } else {
        EXIT_OK
    })
}

/// Adds the file, or the `*.rs` files under the directory, to `files`. A directory
/// named here is searched whatever its name. Reports errors on stderr and returns
/// `false` if there were any.
fn collect(path: &Path, files: &mut Vec<PathBuf>) -> bool {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => walk(path, files),
        Ok(_) => {
            files.push(path.to_owned());
            true
        }
        Err(error) => {
            report_error(path, &error);
            false
        }
    }
}

/// Adds the `*.rs` files under `dir` to `files`, skipping `target` and directories
/// whose name starts with `.`. Symbolic links to directories aren't followed, so a
/// link loop can't make it run forever. Reports errors on stderr and returns `false`
/// if there were any.
fn walk(dir: &Path, files: &mut Vec<PathBuf>) -> bool {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            report_error(dir, &error);
            return false;
        }
    };
    let mut ok = true;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                report_error(dir, &error);
                ok = false;
                continue;
            }
        };
        let name = entry.file_name();
        // `src/view.rs` rather than `./src/view.rs` for the default path.
        let path = if dir == Path::new(".") {
            PathBuf::from(&name)
        } else {
            dir.join(&name)
        };
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(error) => {
                report_error(&path, &error);
                ok = false;
                continue;
            }
        };
        if file_type.is_dir() {
            if !is_skipped_dir(&name) {
                ok &= walk(&path, files);
            }
        } else if path.extension() == Some(OsStr::new("rs")) && path.is_file() {
            files.push(path);
        }
    }
    ok
}

fn is_skipped_dir(name: &OsStr) -> bool {
    name == "target" || name.as_encoded_bytes().starts_with(b".")
}

/// Writes `contents` to a new temporary file in the same directory and renames it over
/// the file, so an interrupted run never leaves a half-written file (`doc/cli.md` ›
/// Fix behaviour). A symbolic link is followed, so the link stays a link. The file
/// keeps its permissions, and a read-only file is an error.
fn write_atomically(path: &Path, contents: &str) -> io::Result<()> {
    let target = fs::canonicalize(path)?;
    let permissions = fs::metadata(&target)?.permissions();
    if permissions.readonly() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the file is read-only",
        ));
    }
    let Some(name) = target.file_name() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
    };
    let mut temp_name = OsString::from(".");
    temp_name.push(name);
    temp_name.push(format!(".unclump-{}.tmp", process::id()));
    let temp = target.with_file_name(temp_name);

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let written = file
        .write_all(contents.as_bytes())
        .and_then(|()| file.set_permissions(permissions))
        .and_then(|()| file.sync_all());
    // Closed before the rename, which fails on Windows while the file is open.
    drop(file);
    let result = written.and_then(|()| fs::rename(&temp, &target));
    if result.is_err() {
        // Best effort: the original error is the one to report.
        let _ = fs::remove_file(&temp);
    }
    result
}

fn report_error(path: &Path, error: &io::Error) {
    eprintln!("unclump: {}: {error}", path.display());
}

/// Reports that the grammar failed to load, which stops the run.
fn grammar_failed(error: &ParseError) -> u8 {
    eprintln!("unclump: {error}");
    EXIT_ERROR
}
