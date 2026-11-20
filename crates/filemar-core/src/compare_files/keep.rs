//! "Select duplicates": which file of a duplicate group is kept (every other one is selected). The files come in
//! the list's order; a rule picks one, and ties go to the list's order.

use std::path::Path;

/// How the kept file of a duplicate group is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Keep {
    /// The one modified longest ago.
    Oldest,
    /// The one modified last.
    Newest,
    /// The one with the shortest path (fewest characters).
    ShortestPath,
    /// One whose name carries no copy mark ("a (2).jpg", "a - Copy.jpg", "Copy of a.jpg").
    OriginalName,
    /// The first in the list's order.
    FirstInList,
}

/// One file of a group as the list shows it.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    pub path: &'a Path,
    /// Last modified, seconds since 1970.
    pub modified: i64,
}

/// The index of the file to keep among `candidates` (one group's files in the list's order); `None` when empty.
pub fn kept(rule: Keep, candidates: &[Candidate<'_>]) -> Option<usize> {
    let key = |c: &Candidate<'_>| -> i128 {
        match rule {
            Keep::Oldest => c.modified as i128,
            Keep::Newest => -(c.modified as i128),
            Keep::ShortestPath => c.path.as_os_str().len() as i128,
            Keep::OriginalName => c.path.file_name().is_some_and(has_copy_mark) as i128,
            Keep::FirstInList => 0,
        }
    };
    // `min_by_key` keeps the first of equal keys: the list's order breaks ties.
    candidates.iter().enumerate().min_by_key(|(_, c)| key(c)).map(|(i, _)| i)
}

/// Whether a file name looks like a copy: "a (2).txt", "a (copy).txt", "a - Copy.txt", "a copy 2.txt",
/// "a - Kopie.txt", "Copy of a.txt" (English and German, any case).
pub fn has_copy_mark(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_lowercase();
    let stem = match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => &name[..],
    };
    let stem = stem.trim_end();
    if stem.starts_with("copy of ") || stem.starts_with("kopie von ") {
        return true;
    }
    // A name in parentheses alone ("(2).txt") is no copy of anything.
    if let Some(inner) = stem.strip_suffix(')').and_then(|s| s.rfind('(').filter(|&o| o > 0).map(|o| &s[o + 1..])) {
        let number = !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit());
        if number || inner.contains("copy") || inner.contains("kopie") {
            return true;
        }
    }
    let without_number = stem.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    ["copy", "kopie"]
        .iter()
        .any(|word| without_number.strip_suffix(word).is_some_and(|before| before.ends_with([' ', '-', '_'])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn candidates<'a>(files: &'a [(&'a str, i64)]) -> Vec<Candidate<'a>> {
        files.iter().map(|(path, modified)| Candidate { path: Path::new(path), modified: *modified }).collect()
    }

    #[test]
    fn each_rule_picks_its_file_and_ties_go_to_the_list_order() {
        let files = [("/b/long/name.jpg", 30), ("/a/x.jpg", 10), ("/a/x (2).jpg", 10), ("/b/y.jpg", 50)];
        let c = candidates(&files);
        assert_eq!(kept(Keep::Oldest, &c), Some(1));
        assert_eq!(kept(Keep::Newest, &c), Some(3));
        assert_eq!(kept(Keep::ShortestPath, &c), Some(1));
        assert_eq!(kept(Keep::OriginalName, &c), Some(0));
        assert_eq!(kept(Keep::FirstInList, &c), Some(0));
        assert_eq!(kept(Keep::FirstInList, &[]), None);
    }

    #[test]
    fn copy_marks() {
        let marked = ["a (2).txt", "a(3)", "a (copy).txt", "a (another copy).txt", "a - Copy.txt", "a - Copy (2).txt"];
        let marked2 = ["a copy 2.txt", "a_copy.txt", "a - Kopie.txt", "Copy of a.txt", "Kopie von a.txt", "A COPY.TXT"];
        for name in marked.iter().chain(&marked2) {
            assert!(has_copy_mark(OsStr::new(name)), "{name}");
        }
        for name in ["a.txt", "copy.txt", "photo 2.jpg", "IMG_1234.jpg", "scopy.txt", "(2).txt", "a (b).txt", ".copy"] {
            assert!(!has_copy_mark(OsStr::new(name)), "{name}");
        }
    }
}
