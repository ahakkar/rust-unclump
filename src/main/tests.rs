use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

/// Needs `blank-before-block` above line 3 and `blank-after-block` above line 6.
const UNFIXED: &str =
    "fn f() {\n    let a = 1;\n    if a > 0 {\n        g();\n    }\n    h();\n}\n";

/// A directory under the system's temporary directory, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = env::temp_dir().join(format!("unclump-test-{}-{name}", process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixed() -> String {
    unclump::fix(UNFIXED).unwrap().unwrap()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn run_fix(path: &Path) -> u8 {
    let mut out = Vec::new();
    run(true, &[path.to_owned()], &mut out).unwrap()
}

#[test]
fn search_skips_symbolic_links() {
    let dir = TempDir::new("search-links");
    let tree = dir.path("tree");
    fs::create_dir_all(dir.path("other")).unwrap();
    fs::create_dir_all(&tree).unwrap();
    let outside = dir.write("other/outside.rs", UNFIXED);
    let inside = dir.write("tree/inside.rs", UNFIXED);
    symlink(&outside, tree.join("link.rs")).unwrap();
    symlink(dir.path("other"), tree.join("linked-dir")).unwrap();

    let mut files = Vec::new();
    assert!(collect(&tree, &mut files));
    assert_eq!(files, vec![inside.clone()]);

    assert_eq!(run_fix(&tree), EXIT_OK);
    assert_eq!(read(&inside), fixed());
    assert_eq!(read(&outside), UNFIXED);
}

#[test]
fn link_named_on_command_line_is_fixed_through_target() {
    let dir = TempDir::new("named-link");
    let target = dir.write("target.rs", UNFIXED);
    let link = dir.path("link.rs");
    symlink(&target, &link).unwrap();

    let mut out = Vec::new();
    assert_eq!(
        run(false, std::slice::from_ref(&link), &mut out).unwrap(),
        EXIT_VIOLATIONS
    );
    assert_eq!(run_fix(&link), EXIT_OK);
    assert_eq!(read(&target), fixed());
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
}

/// Only `name` is left in `dir`, so no temporary file stayed behind.
fn assert_only(dir: &TempDir, names: &[&str]) {
    let mut found: Vec<String> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    assert_eq!(found, names);
}

#[test]
fn refuses_file_changed_after_read() {
    let dir = TempDir::new("changed");
    let path = dir.write("a.rs", UNFIXED);
    let source = read_source(&path).unwrap();
    let saved = format!("{UNFIXED}// saved by an editor\n");
    fs::write(&path, &saved).unwrap();

    let error = write_atomically(&source, &fixed()).unwrap_err();
    assert_eq!(error.to_string(), "file changed during the run");
    assert_eq!(read(&path), saved);
    assert_only(&dir, &["a.rs"]);
}

#[test]
fn refuses_file_replaced_with_link_after_read() {
    let dir = TempDir::new("swapped");
    let path = dir.write("a.rs", UNFIXED);
    let victim = dir.write("victim", "precious\n");
    let source = read_source(&path).unwrap();
    fs::remove_file(&path).unwrap();
    symlink(&victim, &path).unwrap();

    let error = write_atomically(&source, &fixed()).unwrap_err();
    assert_eq!(error.to_string(), "file changed during the run");
    assert_eq!(read(&victim), "precious\n");
    assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
    assert_only(&dir, &["a.rs", "victim"]);
}

#[test]
fn refuses_hard_linked_file() {
    let dir = TempDir::new("hard-link");
    let path = dir.write("a.rs", UNFIXED);
    fs::hard_link(&path, dir.path("b.rs")).unwrap();

    assert_eq!(run_fix(&path), EXIT_ERROR);
    assert_eq!(read(&path), UNFIXED);
    assert_only(&dir, &["a.rs", "b.rs"]);
}

#[test]
fn refuses_read_only_file() {
    let dir = TempDir::new("read-only");
    let path = dir.write("a.rs", UNFIXED);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();

    assert_eq!(run_fix(&path), EXIT_ERROR);
    assert_eq!(read(&path), UNFIXED);
}

#[test]
fn temp_file_is_private() {
    let dir = TempDir::new("temp-mode");
    let path = dir.write("a.rs", UNFIXED);
    let (temp, file) = create_temp(&path).unwrap();
    let mode = file.metadata().unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "mode {mode:o}");
    fs::remove_file(temp).unwrap();
}

#[test]
fn fixed_file_keeps_permissions() {
    let dir = TempDir::new("keep-mode");
    let path = dir.write("a.rs", UNFIXED);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

    assert_eq!(run_fix(&path), EXIT_OK);
    assert_eq!(read(&path), fixed());
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o7777, 0o640);
    assert_only(&dir, &["a.rs"]);
}

#[test]
fn control_characters_in_names_are_escaped() {
    assert_eq!(
        shown(Path::new("a\x1b[2Jb\n\tc.rs")),
        "a\\u{1b}[2Jb\\n\\tc.rs"
    );
    assert_eq!(shown(Path::new("src/näkymä.rs")), "src/näkymä.rs");

    let dir = TempDir::new("escape");
    let path = dir.write("x\x1b[31m.rs", UNFIXED);
    let mut out = Vec::new();
    assert_eq!(run(false, &[path], &mut out).unwrap(), EXIT_VIOLATIONS);
    let out = String::from_utf8(out).unwrap();
    assert!(!out.contains('\x1b'));
    assert!(
        out.contains("x\\u{1b}[31m.rs:3: missing blank line"),
        "{out}"
    );
}
