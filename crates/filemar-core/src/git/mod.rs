//! Git status of a folder's items: `git status --porcelain=v1 -z -b --ignored` (run by the app on a worker, with the
//! arguments of [`safe`]) parsed into one state per item of the shown folder; a folder item gets the most important
//! state of anything below it.

pub mod safe;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Runs git with these arguments and extra environment in the shown folder and returns its standard output, or
/// `None` when it failed (an exit code not among the accepted ones) or could not start.
pub type RunGit<'a> = &'a dyn Fn(&[&str], &[(&str, &str)], &[i32]) -> Option<Vec<u8>>;

/// State of an item, most important last (a folder shows the highest state of its contents).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GitState {
    Ignored,
    Untracked,
    Deleted,
    Renamed,
    Added,
    Modified,
    Conflicted,
}

impl GitState {
    /// One-letter code shown in the Git column (like the editors: U untracked, A added, M modified …).
    pub fn letter(self) -> &'static str {
        match self {
            GitState::Ignored => "!",
            GitState::Untracked => "U",
            GitState::Deleted => "D",
            GitState::Renamed => "R",
            GitState::Added => "A",
            GitState::Modified => "M",
            GitState::Conflicted => "C",
        }
    }

    /// US English name (tooltip).
    pub fn label(self) -> &'static str {
        match self {
            GitState::Ignored => "Ignored",
            GitState::Untracked => "Untracked",
            GitState::Deleted => "Deleted",
            GitState::Renamed => "Renamed",
            GitState::Added => "Added",
            GitState::Modified => "Modified",
            GitState::Conflicted => "Conflict",
        }
    }
}

/// Git status of one shown folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderStatus {
    /// Current branch ("" for a detached HEAD).
    pub branch: String,
    /// "ahead 1, behind 2" as git writes it, or "".
    pub tracking: String,
    /// State per item name of the folder.
    pub items: HashMap<String, GitState>,
    /// The state of every item: the folder is (inside) an untracked or ignored folder, which git reports only as a
    /// whole ("?? build/"), so its items are not listed.
    pub all: Option<GitState>,
}

impl FolderStatus {
    /// The state of the item `name` of the folder.
    pub fn state(&self, name: &str) -> Option<GitState> {
        self.items.get(name).copied().or(self.all)
    }
}

/// Reads the Git status of `folder` (blocking: call from a worker); `None` outside a repository or when git failed.
/// The repository may be of unknown origin (an extracted archive, a download): [`safe`] keeps its configuration
/// from starting programs. With `ignore_case` (Windows) the folder's path may differ in case from git's paths.
pub fn read_status(folder: &Path, ignore_case: bool, run: RunGit) -> Option<FolderStatus> {
    let root = find_root(folder, &|p| p.symlink_metadata().is_ok())?;
    let relative = folder.strip_prefix(&root).ok()?;
    let mut prefix = String::new();
    for part in relative.components() {
        prefix.push_str(&part.as_os_str().to_string_lossy());
        prefix.push('/');
    }
    let filters = run(&safe::LIST_FILTERS, &safe::ENV, &[0, 1])?;
    let overrides = safe::filter_overrides(&filters)?;
    let mut args = safe::BEFORE_STATUS.to_vec();
    args.extend(overrides.iter().map(String::as_str));
    args.extend(safe::STATUS_ARGS);
    let output = run(&args, &safe::ENV, &[0])?;
    Some(parse_status(&output, &prefix, ignore_case))
}

/// The repository's work tree containing `folder`: the nearest ancestor with a `.git` entry (folder or file).
pub fn find_root(folder: &Path, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    let mut dir = Some(folder);
    while let Some(d) = dir {
        if exists(&d.join(".git")) {
            return Some(d.to_path_buf());
        }
        dir = d.parent();
    }
    None
}

/// Parses the output of `git status --porcelain=v1 -z -b --ignored` run in `folder`, where `prefix` is the
/// folder's path relative to the work tree root with `/` separators ("" for the root itself, else ending in `/`).
/// With `ignore_case` (Windows) the prefix may differ in case from the paths git writes (an address typed in
/// another case).
pub fn parse_status(output: &[u8], prefix: &str, ignore_case: bool) -> FolderStatus {
    let mut status = FolderStatus::default();
    let text = String::from_utf8_lossy(output);
    let mut entries = text.split('\0');
    // The length of the folder `all` comes from: the innermost one decides ("?? a/" and "!! a/b/").
    let mut all_from = 0;
    while let Some(entry) = entries.next() {
        if entry.len() < 3 {
            continue;
        }
        let (code, path) = entry.split_at(2);
        let path = &path[1..];
        if code == "##" {
            branch_line(path, &mut status);
            continue;
        }
        let state = state_of(code);
        if code.contains('R') || code.contains('C') {
            // The original path of a rename or copy follows as its own entry.
            entries.next();
        }
        let Some(state) = state else { continue };
        if path.ends_with('/') && strip_prefix(prefix, path, ignore_case).is_some() {
            // The shown folder is this folder or lies inside it.
            if path.len() > all_from {
                (status.all, all_from) = (Some(state), path.len());
            }
            continue;
        }
        let Some(rest) = strip_prefix(path, prefix, ignore_case) else { continue };
        let name = rest.split('/').next().unwrap_or(rest);
        if name.is_empty() {
            continue;
        }
        // Something ignored deeper inside a folder item ("!! tools/x/target/") says nothing about the folder: it
        // holds tracked files too, else git would report the folder itself as ignored.
        if state == GitState::Ignored && rest.len() > name.len() + 1 {
            continue;
        }
        let slot = status.items.entry(name.to_owned()).or_insert(state);
        *slot = (*slot).max(state);
    }
    status
}

/// `text` without `prefix`; with `ignore_case` the two may differ in case.
fn strip_prefix<'a>(text: &'a str, prefix: &str, ignore_case: bool) -> Option<&'a str> {
    if !ignore_case {
        return text.strip_prefix(prefix);
    }
    let mut rest = text.chars();
    for p in prefix.chars() {
        let c = rest.next()?;
        if c != p && !c.to_lowercase().eq(p.to_lowercase()) {
            return None;
        }
    }
    Some(rest.as_str())
}

fn state_of(code: &str) -> Option<GitState> {
    let b = code.as_bytes();
    let (x, y) = (b[0], b[1]);
    Some(match (x, y) {
        (b'?', b'?') => GitState::Untracked,
        (b'!', b'!') => GitState::Ignored,
        (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D') => GitState::Conflicted,
        (_, b'M') | (b'M', _) | (_, b'T') | (b'T', _) => GitState::Modified,
        (b'A', _) => GitState::Added,
        (b'R', _) | (b'C', _) => GitState::Renamed,
        (b'D', _) | (_, b'D') => GitState::Deleted,
        _ => return None,
    })
}

/// `## main...origin/main [ahead 1]`, `## HEAD (no branch)`, `## No commits yet on main`.
fn branch_line(line: &str, status: &mut FolderStatus) {
    let line = line.strip_prefix("No commits yet on ").unwrap_or(line);
    let (head, tracking) = match line.split_once(" [") {
        Some((head, rest)) => (head, rest.trim_end_matches(']')),
        None => (line, ""),
    };
    let branch = head.split("...").next().unwrap_or(head);
    status.branch = if branch.starts_with("HEAD (") { String::new() } else { branch.to_owned() };
    status.tracking = tracking.to_owned();
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &[u8] = b"## main...origin/main [ahead 2]\0 M src/lib.rs\0?? notes.txt\0A  src/new/a.rs\0R  b.rs\0a.rs\0!! target/\0UU src/conflict.rs\0";

    #[test]
    fn root_folder_states() {
        let s = parse_status(OUTPUT, "", false);
        assert_eq!(s.branch, "main");
        assert_eq!(s.tracking, "ahead 2");
        assert_eq!(s.items["notes.txt"], GitState::Untracked);
        assert_eq!(s.items["src"], GitState::Conflicted, "folder shows the most important state below it");
        assert_eq!(s.items["b.rs"], GitState::Renamed);
        assert!(!s.items.contains_key("a.rs"), "the original path of a rename is skipped");
        assert_eq!(s.items["target"], GitState::Ignored);
    }

    #[test]
    fn something_ignored_deeper_inside_a_folder_leaves_the_folder_alone() {
        let output = b"## main\0!! tools/x/target/\0!! dist/\0";
        let root = parse_status(output, "", false);
        assert_eq!(root.items.get("tools"), None);
        assert_eq!(root.items["dist"], GitState::Ignored);
        assert_eq!(parse_status(output, "tools/", false).items.get("x"), None);
        assert_eq!(parse_status(output, "tools/x/", false).items["target"], GitState::Ignored);
    }

    #[test]
    fn subfolder_states() {
        let s = parse_status(OUTPUT, "src/", false);
        assert_eq!(s.items.len(), 3);
        assert_eq!(s.items["lib.rs"], GitState::Modified);
        assert_eq!(s.items["new"], GitState::Added);
        assert_eq!(s.items["conflict.rs"], GitState::Conflicted);
    }

    #[test]
    fn a_folder_inside_an_untracked_or_ignored_one_has_its_state_everywhere() {
        let output = b"## main\0?? notes/\0!! target/\0";
        assert_eq!(parse_status(output, "", false).all, None);
        assert_eq!(parse_status(output, "notes/", false).all, Some(GitState::Untracked));
        assert_eq!(parse_status(output, "notes/2026/", false).state("a.txt"), Some(GitState::Untracked));
        assert_eq!(parse_status(output, "target/debug/", false).all, Some(GitState::Ignored));
        assert_eq!(parse_status(output, "notesx/", false).all, None);
        // The innermost folder decides.
        let nested = b"?? a/\0!! a/b/\0";
        assert_eq!(parse_status(nested, "a/b/c/", false).all, Some(GitState::Ignored));
        assert_eq!(parse_status(nested, "a/", false).all, Some(GitState::Untracked));
    }

    #[test]
    fn the_prefix_may_differ_in_case_where_names_do() {
        assert_eq!(parse_status(OUTPUT, "SRC/", false).items.len(), 0);
        let s = parse_status(OUTPUT, "SRC/", true);
        assert_eq!(s.items["lib.rs"], GitState::Modified);
        assert_eq!(parse_status("?? Über/\0".as_bytes(), "über/x/", true).all, Some(GitState::Untracked));
    }

    #[test]
    fn detached_head_and_new_repository() {
        let s = parse_status(b"## HEAD (no branch)\0", "", false);
        assert_eq!(s.branch, "");
        let s = parse_status(b"## No commits yet on trunk\0", "", false);
        assert_eq!(s.branch, "trunk");
    }

    #[test]
    fn root_is_the_nearest_folder_with_git() {
        let exists = |p: &Path| p == Path::new("/w/repo/.git");
        assert_eq!(find_root(Path::new("/w/repo/src/x"), &exists), Some(PathBuf::from("/w/repo")));
        assert_eq!(find_root(Path::new("/w/other"), &exists), None);
    }
}

#[cfg(test)]
mod hostile_repo_tests;
