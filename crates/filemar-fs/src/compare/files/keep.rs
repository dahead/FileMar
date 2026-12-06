//! "Select duplicates": which file of a duplicate group is kept (every other one is selected). The files come in
//! the list's order; a rule picks one, and ties go to the list's order.

use crate::path::{CopyMark, FOREIGN_COPY_PREFIXES, FOREIGN_COPY_WORDS};
use crate::time::Timestamp;
use std::path::Path;
use std::sync::OnceLock;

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

impl Keep {
    /// Every rule, in the order the menus offer them.
    pub const ALL: [Keep; 5] = [Keep::FirstInList, Keep::Oldest, Keep::Newest, Keep::ShortestPath, Keep::OriginalName];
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
/// "a - Kopie.txt", "Copy of a.txt" (any case): the marks other programs use in English and German, and the copy
/// mark of every language filemar speaks. The answer does not depend on the language chosen.
pub(crate) fn has_copy_mark(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_lowercase();
    let stem = match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => &name[..],
    };
    let stem = stem.trim_end();
    let words = CopyWords::get();
    let prefixed = |word: &String| stem.strip_prefix(word.as_str()).is_some_and(|rest| rest.starts_with(SEPARATORS));
    if words.before.iter().any(prefixed) {
        return true;
    }
    // A name in parentheses alone ("(2).txt") is no copy of anything.
    if let Some(inner) = stem.strip_suffix(')').and_then(|s| s.rfind('(').filter(|&o| o > 0).map(|o| &s[o + 1..])) {
        let number = !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit());
        if number || words.after.iter().any(|w| inner.contains(w.as_str())) {
            return true;
        }
    }
    let without_number = stem.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    words.after.iter().any(|word| without_number.strip_suffix(word.as_str()).is_some_and(|b| b.ends_with(SEPARATORS)))
}

/// What separates a copy mark from the name.
const SEPARATORS: [char; 3] = [' ', '-', '_'];

/// The words that mark a copy, lower case, without the separators around them, none empty.
struct CopyWords {
    /// Before the original name.
    before: Vec<String>,
    /// After the original name.
    after: Vec<String>,
}

impl CopyWords {
    /// Made once: the embedded languages do not change while filemar runs.
    fn get() -> &'static CopyWords {
        static WORDS: OnceLock<CopyWords> = OnceLock::new();
        WORDS.get_or_init(|| {
            let word = |part: &str| part.trim_matches(SEPARATORS).to_lowercase();
            let mut words = CopyWords {
                before: FOREIGN_COPY_PREFIXES.iter().map(|w| word(w)).collect(),
                after: FOREIGN_COPY_WORDS.iter().map(|w| word(w)).collect(),
            };
            for mark in CopyMark::all() {
                words.before.push(word(mark.before));
                words.after.push(word(mark.after));
            }
            for list in [&mut words.before, &mut words.after] {
                list.retain(|w| !w.is_empty());
                list.sort_unstable();
                list.dedup();
            }
            words
        })
    }
}
