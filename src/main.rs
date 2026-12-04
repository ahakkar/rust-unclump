//! Command line for unclump: argument parsing, directory search, output and exit codes
//! (`doc/cli.md`). Uses only `std`.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};

use unclump::ParseError;

#[cfg(all(test, unix))]
#[path = "main/tests.rs"]
mod tests;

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
              are searched for *.rs files, skipping `target`, directories whose
              name starts with `.`, and symbolic links. A file given here is
              checked whatever its extension, and a symbolic link given here is
              followed.

Options:
  --fix       Insert the missing blank lines in place
  --help      Print this help
  --version   Print the version
  --          End the options, so that a path can start with `-`

--fix refuses to write a file that is read-only, changed during the run, owned
by another user or has more than one hard link.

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
        let name = shown(file);

        let source = match read_source(file) {
            Ok(source) => source,
            Err(error) => {
                report_error(file, &error);
                failed = true;
                continue;
            }
        };

        let report = match unclump::check(&source.text) {
            Ok(report) => report,
            Err(error) => return Ok(grammar_failed(&error)),
        };

        for line in &report.skipped {
            eprintln!("{name}:{line}: skipped block with syntax errors");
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
                    "{name}:{}: missing blank line [{}]",
                    violation.line,
                    rules.join(", ")
                )?;
            }

            continue;
        }

        let fixed = match unclump::fix(&source.text) {
            Ok(Some(fixed)) => fixed,
            Ok(None) => continue,
            Err(error) => return Ok(grammar_failed(&error)),
        };

        if let Err(error) = write_atomically(&source, &fixed) {
            report_error(file, &error);
            failed = true;
            continue;
        }

        // `fix` inserts one line for each violation, as violations are one per line.
        let count = report.violations.len();
        let plural = if count == 1 { "" } else { "s" };
        writeln!(out, "{name}: inserted {count} blank line{plural}")?;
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

/// Adds the `*.rs` files under `dir` to `files`, skipping `target`, directories whose
/// name starts with `.`, and symbolic links. A link to a directory isn't followed, so
/// a link loop can't make it run forever, and a link to a file is skipped, so `--fix`
/// can't change a file outside `dir` (`doc/cli.md` › Command line). Reports errors on
/// stderr and returns `false` if there were any.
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
        } else if file_type.is_file() && path.extension() == Some(OsStr::new("rs")) {
            files.push(path);
        }
    }

    ok
}

fn is_skipped_dir(name: &OsStr) -> bool {
    name == "target" || name.as_encoded_bytes().starts_with(b".")
}

/// A file read for checking, with what `write_atomically` needs to replace it safely.
struct Source {
    /// The path with its symbolic links resolved, once, before the read.
    resolved: PathBuf,
    /// The file as it was read, to see whether it changed before the write.
    metadata: Metadata,
    text: String,
}

/// Resolves the path once and reads the file through the resolved path (`doc/cli.md`
/// › Safe write). A file that isn't UTF-8 is an error.
fn read_source(path: &Path) -> io::Result<Source> {
    let resolved = fs::canonicalize(path)?;
    let mut file = File::open(&resolved)?;
    let metadata = file.metadata()?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(Source {
        resolved,
        metadata,
        text,
    })
}

/// Writes `contents` to a new temporary file in the same directory and renames it over
/// the file that `source` was read from, so an interrupted run never leaves a
/// half-written file (`doc/cli.md` › Fix behaviour and Safe write). The file keeps its
/// permissions. A file that is read-only, owned by another user, has more than one hard
/// link or changed since it was read is an error and is left as it is.
fn write_atomically(source: &Source, contents: &str) -> io::Result<()> {
    let target = &source.resolved;
    let permissions = source.metadata.permissions();

    if permissions.readonly() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the file is read-only",
        ));
    }

    check_links(&source.metadata)?;

    let (temp, mut file) = create_temp(target)?;
    let written = check_owner(&file, &source.metadata)
        .and_then(|()| file.write_all(contents.as_bytes()))
        .and_then(|()| file.set_permissions(permissions))
        .and_then(|()| file.sync_all());

    // Closed before the rename, which fails on Windows while the file is open.
    drop(file);
    let result = written
        .and_then(|()| check_unchanged(target, &source.metadata))
        .and_then(|()| fs::rename(&temp, target));

    if result.is_err() {
        // Best effort: the original error is the one to report.
        let _ = fs::remove_file(&temp);
    }

    result
}

/// Creates the temporary file next to `target`. On Unix only the owner can read it,
/// until it gets the original's permissions after the content is written.
fn create_temp(target: &Path) -> io::Result<(PathBuf, File)> {
    let Some(name) = target.file_name() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
    };

    let mut temp_name = OsString::from(".");
    temp_name.push(name);
    temp_name.push(format!(".unclump-{}.tmp", process::id()));
    let temp = target.with_file_name(temp_name);

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(&temp)?;
    Ok((temp, file))
}

/// Refuses a file with more than one hard link, because the rename would only replace
/// one of its names.
#[cfg(unix)]
fn check_links(metadata: &Metadata) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;

    if metadata.nlink() > 1 {
        return Err(io::Error::other("the file has more than one hard link"));
    }

    Ok(())
}

#[cfg(not(unix))]
fn check_links(_metadata: &Metadata) -> io::Result<()> {
    Ok(())
}

/// Refuses a file owned by another user, because the new file would belong to the user
/// running unclump. `std` can't tell the user ID, but the new `temp` file has it.
#[cfg(unix)]
fn check_owner(temp: &File, original: &Metadata) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;

    if temp.metadata()?.uid() != original.uid() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the file is owned by another user",
        ));
    }

    Ok(())
}

#[cfg(not(unix))]
fn check_owner(_temp: &File, _original: &Metadata) -> io::Result<()> {
    Ok(())
}

/// Checks, without following links, that `target` is still the file that was read.
fn check_unchanged(target: &Path, read: &Metadata) -> io::Result<()> {
    match fs::symlink_metadata(target) {
        Ok(now) if same_file(read, &now) => Ok(()),
        Ok(_) => Err(io::Error::other("file changed during the run")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(io::Error::other("file changed during the run"))
        }
        Err(error) => Err(error),
    }
}

fn same_file(a: &Metadata, b: &Metadata) -> bool {
    let same = a.file_type() == b.file_type()
        && a.len() == b.len()
        && a.modified().ok() == b.modified().ok();
    #[cfg(unix)]
    let same = {
        use std::os::unix::fs::MetadataExt;
        same && a.dev() == b.dev() && a.ino() == b.ino()
    };

    same
}

/// The path for output, with control characters escaped, so that a file name can't
/// change the terminal (`doc/cli.md` › Output).
fn shown(path: &Path) -> String {
    let mut shown = String::new();

    for c in path.display().to_string().chars() {
        if c.is_control() {
            shown.extend(c.escape_debug());
        } else {
            shown.push(c);
        }
    }

    shown
}

fn report_error(path: &Path, error: &io::Error) {
    eprintln!("unclump: {}: {error}", shown(path));
}

/// Reports that the grammar failed to load, which stops the run.
fn grammar_failed(error: &ParseError) -> u8 {
    eprintln!("unclump: {error}");
    EXIT_ERROR
}
