//! Comparing two folders: every item is only in its folder, newer, older, different (same time, another size; or a
//! file and a folder of one name) or the same. Items are matched by name (case-insensitively on Windows); folders
//! are compared by existence only.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Modification times closer than this count as equal (FAT stores times in 2-second steps).
const TIME_TOLERANCE: i64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Same,
    /// No item of that name in the other folder.
    OnlyHere,
    /// Modified later than the other folder's item.
    Newer,
    Older,
    /// Same time, different size – or a file and a folder of the same name.
    Different,
}

impl Mark {
    /// Worth copying to the other side ("Select differences").
    pub fn differs(self) -> bool {
        matches!(self, Mark::OnlyHere | Mark::Newer | Mark::Different)
    }

    /// The id the mark is registered with (none for items that are the same).
    pub fn id(self) -> Option<&'static str> {
        match self {
            Mark::Same => None,
            Mark::OnlyHere => Some("only-here"),
            Mark::Newer => Some("newer"),
            Mark::Older => Some("older"),
            Mark::Different => Some("different"),
        }
    }
}

/// One item of a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// A folder or a link to one.
    pub dir: bool,
    pub size: u64,
    /// Seconds since the Unix epoch (of the link itself for a link).
    pub modified: i64,
}

/// The items of `folder`; names that are not UTF-8 are left out (the folder data names items by `&str`).
pub fn read(folder: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let Ok(entry) = entry else { continue };
        let Ok(name) = entry.file_name().into_string() else { continue };
        // Not followed: a link has its own time; a link to a folder counts as a folder.
        let Ok(meta) = entry.metadata() else { continue };
        let dir = if meta.file_type().is_symlink() {
            entry.path().metadata().is_ok_and(|m| m.is_dir())
        } else {
            meta.is_dir()
        };
        let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        out.push(Entry {
            name,
            dir,
            size: if dir { 0 } else { meta.len() },
            modified: modified.map_or(0, |d| d.as_secs() as i64),
        });
    }
    Ok(out)
}

fn key(name: &str, insensitive: bool) -> Cow<'_, str> {
    if insensitive { Cow::Owned(name.to_lowercase()) } else { Cow::Borrowed(name) }
}

/// Marks for every item of `a` and of `b` (indexed like them); `insensitive`: names match regardless of case.
pub fn compare(a: &[Entry], b: &[Entry], insensitive: bool) -> (Vec<Mark>, Vec<Mark>) {
    let by_name: HashMap<Cow<'_, str>, usize> =
        b.iter().enumerate().map(|(j, e)| (key(&e.name, insensitive), j)).collect();
    let mut marks_a = vec![Mark::OnlyHere; a.len()];
    let mut marks_b = vec![Mark::OnlyHere; b.len()];
    for (item, mark) in a.iter().zip(&mut marks_a) {
        let Some(&j) = by_name.get(&key(&item.name, insensitive)) else { continue };
        let other = &b[j];
        let (here, there) = if item.dir || other.dir {
            if item.dir == other.dir { (Mark::Same, Mark::Same) } else { (Mark::Different, Mark::Different) }
        } else if item.modified - other.modified > TIME_TOLERANCE {
            (Mark::Newer, Mark::Older)
        } else if other.modified - item.modified > TIME_TOLERANCE {
            (Mark::Older, Mark::Newer)
        } else if item.size != other.size {
            (Mark::Different, Mark::Different)
        } else {
            (Mark::Same, Mark::Same)
        };
        *mark = here;
        marks_b[j] = there;
    }
    (marks_a, marks_b)
}

/// Totals of one side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub only_here: usize,
    pub newer: usize,
    pub older: usize,
    pub different: usize,
}

pub fn counts(marks: &[Mark]) -> Counts {
    let mut c = Counts::default();
    for mark in marks {
        match mark {
            Mark::OnlyHere => c.only_here += 1,
            Mark::Newer => c.newer += 1,
            Mark::Older => c.older += 1,
            Mark::Different => c.different += 1,
            Mark::Same => {}
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(items: &[(&str, u64, i64, bool)]) -> Vec<Entry> {
        items.iter().map(|&(name, size, modified, dir)| Entry { name: name.into(), dir, size, modified }).collect()
    }

    #[test]
    fn marks_both_sides() {
        let a =
            entries(&[("same", 1, 100, false), ("new", 1, 200, false), ("only", 1, 1, false), ("size", 5, 50, false)]);
        let b = entries(&[
            ("same", 1, 101, false),
            ("new", 1, 100, false),
            ("size", 6, 50, false),
            ("theirs", 1, 1, false),
        ]);
        let (ma, mb) = compare(&a, &b, false);
        use Mark::*;
        assert_eq!(ma, [Same, Newer, OnlyHere, Different]);
        assert_eq!(mb, [Same, Older, Different, OnlyHere]);
        assert_eq!(counts(&ma), Counts { only_here: 1, newer: 1, older: 0, different: 1 });
    }

    #[test]
    fn names_match_case_insensitively_on_request() {
        let a = entries(&[("Readme.TXT", 1, 1, false)]);
        let b = entries(&[("readme.txt", 1, 1, false)]);
        assert_eq!(compare(&a, &b, true).0, [Mark::Same]);
        assert_eq!(compare(&a, &b, false).0, [Mark::OnlyHere]);
    }

    #[test]
    fn folders_compare_by_existence() {
        let a = entries(&[("dir", 0, 1, true), ("x", 0, 1, true)]);
        let b = entries(&[("dir", 0, 999, true), ("x", 3, 1, false)]);
        assert_eq!(compare(&a, &b, false).0, [Mark::Same, Mark::Different]);
    }

    #[test]
    fn reads_files_folders_and_links_to_folders() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::write(d.join("a.txt"), "hello").unwrap();
        std::fs::create_dir(d.join("sub")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.join("sub"), d.join("to sub")).unwrap();
        let mut seen = read(d).unwrap();
        seen.sort_by(|x, y| x.name.cmp(&y.name));
        assert_eq!((seen[0].name.as_str(), seen[0].dir, seen[0].size), ("a.txt", false, 5));
        assert!(seen[0].modified > 1_600_000_000);
        assert_eq!((seen[1].name.as_str(), seen[1].dir), ("sub", true));
        #[cfg(unix)]
        assert_eq!((seen[2].name.as_str(), seen[2].dir, seen[2].size), ("to sub", true, 0));
        assert!(read(&d.join("missing")).is_err());
    }
}
