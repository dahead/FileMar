//! "Select duplicates": which file of a duplicate group is kept (every other one is selected). The files come in
//! the list's order; a rule picks one, and ties go to the list's order.

use crate::path::CopyMark;
use crate::time::Timestamp;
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
    /// Last modified.
    pub modified: Option<Timestamp>,
}

/// The index of the file to keep among `candidates` (one group's files in the list's order); `None` when empty.
pub fn kept(rule: Keep, candidates: &[Candidate<'_>]) -> Option<usize> {
    let key = |c: &Candidate<'_>| -> i128 {
        match rule {
            // An unknown time counts as the oldest.
            Keep::Oldest => i128::from(Timestamp::order_key(c.modified)),
            Keep::Newest => -i128::from(Timestamp::order_key(c.modified)),
            Keep::ShortestPath => c.path.as_os_str().len() as i128,
            Keep::OriginalName => c.path.file_name().is_some_and(has_copy_mark) as i128,
            Keep::FirstInList => 0,
        }
    };
    // `min_by_key` keeps the first of equal keys: the list's order breaks ties.
    candidates.iter().enumerate().min_by_key(|(_, c)| key(c)).map(|(i, _)| i)
}

/// Whether a file name looks like a copy: "a (2).txt", "a (copy).txt", "a - Copy.txt", "a copy 2.txt",
/// "a - Kopie.txt", "Copy of a.txt" (English and German, any case), and the current language's copy mark
/// ([`CopyMark`]).
pub(crate) fn has_copy_mark(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_lowercase();
    let stem = match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => &name[..],
    };
    let stem = stem.trim_end();
    let mark = CopyMark::current();
    let (before, after) = (mark_word(mark.before), mark_word(mark.after));
    let prefixed =
        |word: &str| !word.is_empty() && stem.strip_prefix(word).is_some_and(|rest| rest.starts_with([' ', '-', '_']));
    if stem.starts_with("copy of ") || stem.starts_with("kopie von ") || prefixed(&before) {
        return true;
    }
    let words = ["copy", "kopie", &after];
    let words = words.iter().filter(|w| !w.is_empty());
    // A name in parentheses alone ("(2).txt") is no copy of anything.
    if let Some(inner) = stem.strip_suffix(')').and_then(|s| s.rfind('(').filter(|&o| o > 0).map(|o| &s[o + 1..])) {
        let number = !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit());
        if number || words.clone().any(|w| inner.contains(w)) {
            return true;
        }
    }
    let without_number = stem.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    words
        .into_iter()
        .any(|word| without_number.strip_suffix(word).is_some_and(|before| before.ends_with([' ', '-', '_'])))
}

/// A part of a copy mark as a word to look for: lowercase, without the spaces, dashes and underscores around it.
fn mark_word(part: &str) -> String {
    part.trim_matches([' ', '-', '_']).to_lowercase()
}
