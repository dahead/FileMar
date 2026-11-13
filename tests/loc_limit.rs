//! Enforces the project rule: every code file has at most 600 lines, counting all lines
//! (code, comments and blank lines). See `CLAUDE.md` and `PLAN.md` §0.

use std::fs;
use std::path::{Path, PathBuf};

const MAX_LINES: usize = 600;

/// File extensions that count as code.
const CODE_EXTENSIONS: &[&str] = &["rs", "ps1", "psm1", "sh", "bash", "py"];

/// File names without a code extension that count as code (build scripts).
const CODE_FILE_NAMES: &[&str] = &["Makefile"];

/// Directory names that are never scanned (build output, VCS data, packaging output).
const SKIPPED_DIRS: &[&str] = &["target", ".git", "dist", "publish", "node_modules"];

fn repo_root() -> PathBuf {
    // This test belongs to crates/filemar-core; the repository root is two levels up.
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repository root")
}

fn collect_code_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    for entry in entries {
        let entry = entry.expect("directory entry");
        let path = entry.path();
        let file_type = entry.file_type().expect("file type");
        if file_type.is_dir() {
            let name = entry.file_name();
            if !SKIPPED_DIRS.iter().any(|s| name == *s) {
                collect_code_files(&path, out);
            }
        } else if file_type.is_file()
            && (path.extension().and_then(|e| e.to_str()).is_some_and(|e| CODE_EXTENSIONS.contains(&e))
                || CODE_FILE_NAMES.iter().any(|n| entry.file_name() == *n))
        {
            out.push(path);
        }
    }
}

fn count_lines(path: &Path) -> usize {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    // Same as an editor's line count: a trailing newline does not start a new line.
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count();
    if bytes.last().is_some_and(|&b| b != b'\n') { newlines + 1 } else { newlines }
}

#[test]
fn no_code_file_exceeds_the_line_limit() {
    let root = repo_root();
    let mut files = Vec::new();
    collect_code_files(&root, &mut files);
    assert!(!files.is_empty(), "no code files found below {}", root.display());

    let mut violations: Vec<(usize, String)> = files
        .iter()
        .map(|f| (count_lines(f), f.strip_prefix(&root).unwrap_or(f).display().to_string()))
        .filter(|(lines, _)| *lines > MAX_LINES)
        .collect();
    violations.sort_unstable_by(|a, b| b.cmp(a));
    let report: String = violations.iter().map(|(lines, file)| format!("\n  {lines:>5}  {file}")).collect();
    assert!(violations.is_empty(), "files over {MAX_LINES} lines (split them by responsibility):{report}");
}

#[test]
fn line_count_matches_editor_semantics() {
    let dir = std::env::temp_dir().join(format!("filemar-loc-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let cases: &[(&str, usize)] = &[("", 0), ("a", 1), ("a\n", 1), ("a\nb", 2), ("a\n\n", 2)];
    for (i, (content, expected)) in cases.iter().enumerate() {
        let file = dir.join(format!("{i}.rs"));
        fs::write(&file, content).unwrap();
        assert_eq!(count_lines(&file), *expected, "content {content:?}");
    }
    fs::remove_dir_all(&dir).unwrap();
}
