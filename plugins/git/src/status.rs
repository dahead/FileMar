//! Git status of a folder's items: parsing `git status --porcelain=v1 -z -b --ignored` (run by [`crate::worker`])
//! into one state per item of the shown folder; a folder item gets the most important state of anything below it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
    pub const ALL: [GitState; 7] = [
        GitState::Ignored,
        GitState::Untracked,
        GitState::Deleted,
        GitState::Renamed,
        GitState::Added,
        GitState::Modified,
        GitState::Conflicted,
    ];

    /// Id of the state's mark.
    pub fn id(self) -> &'static str {
        match self {
            GitState::Ignored => "ignored",
            GitState::Untracked => "untracked",
            GitState::Deleted => "deleted",
            GitState::Renamed => "renamed",
            GitState::Added => "added",
            GitState::Modified => "modified",
            GitState::Conflicted => "conflicted",
        }
    }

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

    /// US English name (tooltip; the host translates it).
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
pub fn parse_status(output: &[u8], prefix: &str) -> FolderStatus {
    let mut status = FolderStatus::default();
    let text = String::from_utf8_lossy(output);
    let mut entries = text.split('\0');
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
        let Some(rest) = path.strip_prefix(prefix) else { continue };
        let name = rest.split('/').next().unwrap_or(rest);
        if name.is_empty() {
            continue;
        }
        let slot = status.items.entry(name.to_owned()).or_insert(state);
        *slot = (*slot).max(state);
    }
    status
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
        let s = parse_status(OUTPUT, "");
        assert_eq!(s.branch, "main");
        assert_eq!(s.tracking, "ahead 2");
        assert_eq!(s.items["notes.txt"], GitState::Untracked);
        assert_eq!(s.items["src"], GitState::Conflicted, "folder shows the most important state below it");
        assert_eq!(s.items["b.rs"], GitState::Renamed);
        assert!(!s.items.contains_key("a.rs"), "the original path of a rename is skipped");
        assert_eq!(s.items["target"], GitState::Ignored);
    }

    #[test]
    fn subfolder_states() {
        let s = parse_status(OUTPUT, "src/");
        assert_eq!(s.items.len(), 3);
        assert_eq!(s.items["lib.rs"], GitState::Modified);
        assert_eq!(s.items["new"], GitState::Added);
        assert_eq!(s.items["conflict.rs"], GitState::Conflicted);
    }

    #[test]
    fn detached_head_and_new_repository() {
        let s = parse_status(b"## HEAD (no branch)\0", "");
        assert_eq!(s.branch, "");
        let s = parse_status(b"## No commits yet on trunk\0", "");
        assert_eq!(s.branch, "trunk");
    }

    #[test]
    fn root_is_the_nearest_folder_with_git() {
        let exists = |p: &Path| p == Path::new("/w/repo/.git");
        assert_eq!(find_root(Path::new("/w/repo/src/x"), &exists), Some(PathBuf::from("/w/repo")));
        assert_eq!(find_root(Path::new("/w/other"), &exists), None);
    }
}
