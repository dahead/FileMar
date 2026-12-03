//! Saved searches: a folder plus criteria (name, file types, content, kind, size, date modified) that the user keeps
//! and opens as a virtual tab (`::Search:<name>`). Each opening searches live below the folder again (no index);
//! the criteria are checked while walking, so the result limit counts matches only. The quick filters of the list
//! are separate from the criteria: they only narrow what a finished search shows.

mod criteria;
mod definition;

pub use criteria::{Hit, parse_date, run};
pub use definition::{Modified, Period, SavedSearch, SavedSearchId, SizeLimit, SizeUnit};

/// The search called `name`.
pub fn by_name<'a>(list: &'a [SavedSearch], name: &str) -> Option<&'a SavedSearch> {
    list.iter().find(|s| s.name == name)
}

/// The search with the id `id`.
pub fn by_id(list: &[SavedSearch], id: SavedSearchId) -> Option<&SavedSearch> {
    list.iter().find(|s| s.id == id)
}

/// Whether another search than the one with id `except` is called `name` (names compare case-insensitively).
pub fn name_taken(list: &[SavedSearch], name: &str, except: SavedSearchId) -> bool {
    let name = name.trim().to_lowercase();
    list.iter().any(|s| s.id != except && s.name.to_lowercase() == name)
}

/// The name a search of `folder` gets when the user gives none: the folder's name, or with `-1`, `-2` … behind it
/// when another search has it already.
pub fn suggest_name(list: &[SavedSearch], folder: &str, except: SavedSearchId, fallback: &str) -> String {
    let trimmed = folder.trim().trim_end_matches(['/', '\\']);
    // A root (`/`) has no name of its own.
    let base = match trimmed.rsplit(['/', '\\']).next() {
        Some(last) if !last.is_empty() => last,
        _ => fallback,
    };
    if !name_taken(list, base, except) {
        return base.to_owned();
    }
    (1..).map(|n| format!("{base}-{n}")).find(|n| !name_taken(list, n, except)).unwrap_or_default()
}

/// Puts `search` into `list`: replaces the entry with its id, else appends it. Returns the index.
pub fn upsert(list: &mut Vec<SavedSearch>, search: SavedSearch) -> usize {
    match list.iter().position(|s| s.id == search.id) {
        Some(i) => {
            list[i] = search;
            i
        }
        None => {
            list.push(search);
            list.len() - 1
        }
    }
}
