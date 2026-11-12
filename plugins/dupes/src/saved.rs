//! The last search's result: what the virtual folder lists. It is kept in the plugin's storage folder
//! (`result.txt`), so a tab showing it survives a restart; before every listing the files that are gone or changed
//! since the search (another size or modification time) drop out, and groups of one file with them.

use crate::scan::{Found, Group, Outcome, seconds};
use std::fmt::Write as _;
use std::io;
use std::path::Path;

/// First line of the file.
const HEADER: &str = "filemar-dupes 1";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    /// The scanned folders (or files), in the order they were picked.
    pub roots: Vec<String>,
    pub groups: Vec<Group>,
    /// Files looked at.
    pub files: usize,
    /// Files and folders that could not be read.
    pub unreadable: usize,
}

impl Saved {
    pub fn new(roots: Vec<String>, outcome: Outcome) -> Saved {
        Saved { roots, groups: outcome.groups, files: outcome.files, unreadable: outcome.unreadable }
    }

    /// The bytes deleting every copy but one frees.
    pub fn wasted(&self) -> u64 {
        self.groups.iter().map(Group::wasted).sum()
    }

    /// Drops the files that are gone or were changed since the search – another size or another modification
    /// time: a copy edited in place is no duplicate any more, and "Select duplicates" must not offer it for
    /// deletion – and the groups left with one file; true when something changed. (A file that only got a new
    /// time drops out as well: a new search finds it again.)
    pub fn prune(&mut self) -> bool {
        let mut changed = false;
        for group in &mut self.groups {
            let before = group.files.len();
            group.files.retain(|f| {
                std::fs::symlink_metadata(&f.path)
                    .is_ok_and(|m| m.is_file() && m.len() == group.size && seconds(&m) == f.modified)
            });
            changed |= group.files.len() != before;
        }
        self.groups.retain(|g| g.files.len() > 1);
        changed
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut out = String::with_capacity(64 * (self.groups.len() + 1));
        let _ = writeln!(out, "{HEADER}\nfiles\t{}\t{}", self.files, self.unreadable);
        for root in &self.roots {
            let _ = writeln!(out, "root\t{}", escape(root));
        }
        for group in &self.groups {
            let _ = writeln!(out, "group\t{}", group.size);
            for f in &group.files {
                let _ = writeln!(out, "{}\t{}", f.modified, escape(&f.path));
            }
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, out)?;
        std::fs::rename(&tmp, path)
    }

    /// `None` when there is no file or it is not one of ours.
    pub fn load(path: &Path) -> Option<Saved> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let mut saved = Saved::default();
        for line in lines {
            let (key, value) = line.split_once('\t')?;
            match key {
                "files" => {
                    let (files, unreadable) = value.split_once('\t')?;
                    (saved.files, saved.unreadable) = (files.parse().ok()?, unreadable.parse().ok()?);
                }
                "root" => saved.roots.push(unescape(value)),
                "group" => saved.groups.push(Group { size: value.parse().ok()?, files: Vec::new() }),
                modified => {
                    let found = Found { path: unescape(value), modified: modified.parse().ok()? };
                    saved.groups.last_mut()?.files.push(found);
                }
            }
        }
        saved.groups.retain(|g| g.files.len() > 1);
        Some(saved)
    }
}

/// Tabs, line breaks and backslashes as `\t`, `\n`, `\\` (Linux names may hold them).
fn escape(text: &str) -> String {
    if !text.contains(['\t', '\n', '\r', '\\']) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(c) => out.push(c),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(path: &str, modified: i64) -> Found {
        Found { path: path.into(), modified }
    }

    #[test]
    fn the_result_survives_saving_and_loading() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("result.txt");
        let saved = Saved {
            roots: vec!["C:\\Users\\me".into(), "/home/me".into()],
            groups: vec![Group { size: 10, files: vec![found("/a\tb", -5), found("/c\nd\\e", 7)] }],
            files: 12,
            unreadable: 1,
        };
        saved.save(&file).unwrap();
        assert_eq!(Saved::load(&file), Some(saved));
        std::fs::write(&file, "something else").unwrap();
        assert_eq!(Saved::load(&file), None);
        assert_eq!(Saved::load(&dir.path().join("missing")), None);
    }

    #[test]
    fn prune_drops_gone_and_changed_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
        // The time the search saw; `edited` got other contents of the same size later.
        let then = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        for n in ["a", "b", "longer", "edited", "d"] {
            std::fs::write(path(n), "1234").unwrap();
            std::fs::File::options().write(true).open(path(n)).unwrap().set_modified(then).unwrap();
        }
        let at = 1_700_000_000;
        let files = ["a", "b", "longer", "edited"].map(|n| found(&path(n), at)).to_vec();
        let mut saved = Saved {
            groups: vec![
                Group { size: 4, files },
                Group { size: 4, files: vec![found(&path("d"), at), found(&path("gone"), at)] },
            ],
            ..Saved::default()
        };
        std::fs::write(path("longer"), "longer").unwrap();
        std::fs::write(path("edited"), "abcd").unwrap();
        assert!(saved.prune());
        assert_eq!(saved.groups.len(), 1);
        let names: Vec<&str> = saved.groups[0].files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, [path("a"), path("b")], "a file edited in place (same size) is no duplicate any more");
        assert!(saved.groups[0].files.iter().all(|f| f.modified == at), "the search's times are kept");
        assert!(!saved.prune());
        assert_eq!(saved.wasted(), 4);
    }
}
