//! The last search's result: what the root "Duplicates" lists. It is kept in the plugin's storage folder
//! (`result.txt`), so a tab showing it survives a restart. After every listing a thread looks at the files: those
//! that are gone or changed since the search (another size or modification time) drop out, and groups of one file
//! with them; files of a volume that is away stay, unlisted, until it is back.

use crate::scan::{Found, Group, Outcome, seconds};
use std::collections::HashMap;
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

/// What a look at a file of the result found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// There, with the size and the modification time the search saw.
    Same,
    /// Gone (its folder is there), or changed since the search: another size or another modification time. A
    /// file that only got a new time counts too – a new search finds it again.
    Changed,
    /// Its folder is not there: nothing can be said about the file.
    Away,
}

/// Looks at `file` of a group of files of `size` bytes.
pub fn look(size: u64, file: &Found) -> Seen {
    let path = Path::new(&file.path);
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.len() == size && seconds(&m) == file.modified => Seen::Same,
        Ok(_) => Seen::Changed,
        Err(_) if path.parent().is_some_and(Path::is_dir) => Seen::Changed,
        Err(_) => Seen::Away,
    }
}

impl Saved {
    pub fn new(roots: Vec<String>, outcome: Outcome) -> Saved {
        Saved { roots, groups: outcome.groups, files: outcome.files, unreadable: outcome.unreadable }
    }

    /// The bytes deleting every copy but one frees.
    pub fn wasted(&self) -> u64 {
        self.groups.iter().map(Group::wasted).sum()
    }

    /// Every file of the result with its group's size: what [`look`] is asked about, outside the result's lock.
    pub fn files(&self) -> Vec<(u64, Found)> {
        self.groups.iter().flat_map(|g| g.files.iter().map(|f| (g.size, f.clone()))).collect()
    }

    /// Takes what a look at the files found (by path). Files that are gone or were changed since the search drop
    /// out – a copy edited in place is no duplicate any more, and "Select duplicates" must not offer it for
    /// deletion – and the groups left with one file; files whose folder is not there are marked as away and stay.
    /// True when what the folder lists changed.
    pub fn apply(&mut self, seen: &HashMap<String, Seen>) -> bool {
        let mut changed = false;
        for group in &mut self.groups {
            let before = group.files.len();
            group.files.retain(|f| seen.get(&f.path) != Some(&Seen::Changed));
            changed |= group.files.len() != before;
            for f in &mut group.files {
                let away = match seen.get(&f.path) {
                    Some(seen) => *seen == Seen::Away,
                    None => f.away,
                };
                changed |= std::mem::replace(&mut f.away, away) != away;
            }
        }
        self.groups.retain(|g| g.files.len() > 1);
        changed
    }

    /// [`look`] at every file and [`Self::apply`] in one go (file access: never on the plugin's thread).
    #[cfg(test)]
    pub fn prune(&mut self) -> bool {
        let seen = self.files().into_iter().map(|(size, f)| (look(size, &f), f.path)).map(|(s, p)| (p, s)).collect();
        self.apply(&seen)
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
                    let found = Found { path: unescape(value), modified: modified.parse().ok()?, away: false };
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
        Found { path: path.into(), modified, away: false }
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

    /// Listing the result while a disk was not mounted dropped its files from the saved result for good.
    #[test]
    fn files_of_a_volume_that_is_away_stay_in_the_result() {
        let dir = tempfile::tempdir().unwrap();
        let path = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
        let then = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        for n in ["a", "b"] {
            std::fs::write(path(n), "1234").unwrap();
            std::fs::File::options().write(true).open(path(n)).unwrap().set_modified(then).unwrap();
        }
        let at = 1_700_000_000;
        let stick = path("stick/copy"); // its folder is not there
        let mut saved = Saved {
            groups: vec![
                Group { size: 4, files: vec![found(&path("a"), at), found(&path("b"), at), found(&stick, at)] },
                Group { size: 4, files: vec![found(&path("a"), at), found(&stick, at)] },
            ],
            ..Saved::default()
        };
        assert!(saved.prune(), "the listing changes");
        assert_eq!(saved.groups.len(), 2, "nothing is forgotten");
        assert!(saved.groups.iter().all(|g| g.files.iter().any(|f| f.path == stick && f.away)));
        assert_eq!(saved.groups.iter().map(Group::listed).collect::<Vec<_>>(), [true, false]);
        assert_eq!(saved.wasted(), 4, "only what can be reached counts");
        // No copy is picked where the file that would stay cannot be reached.
        let picked = crate::keep::pick(&saved.groups, &[], crate::keep::Keep::ShortestPath);
        assert_eq!(picked.len(), 1);
        assert!(!picked.contains(&stick.as_str()));
        assert!(!saved.prune(), "a second look changes nothing");

        // The volume is back: its file counts again.
        std::fs::create_dir(path("stick")).unwrap();
        std::fs::write(&stick, "1234").unwrap();
        std::fs::File::options().write(true).open(&stick).unwrap().set_modified(then).unwrap();
        assert!(saved.prune());
        assert_eq!(saved.wasted(), 12);
    }
}
