//! Searching below a folder: by name (same rules as the filter box) and by content (full-text).
//!
//! Rules: hidden items only if shown; linked folders are not entered unless the [`DirReader`] allows it
//! (cloud roots); results stop at [`SearchOptions::max_results`]; cancellable at any time.

mod content;
mod scan;
pub use content::{ContentHit, LineMatch, content_search, content_search_where};
mod query;
pub use query::ContentQuery;
mod walk;

pub use walk::{SearchOptions, Searched, Unreadable, walk};

mod saved;

pub use saved::{
    Hit as SavedHit, Modified, Period, SavedSearch, SavedSearchId, SearchRoot, SizeLimit, SizeUnit,
    by_id as saved_by_id, date_text, name_taken as saved_name_taken, parse_date, run as run_saved_search,
    suggest_name as suggest_saved_name, upsert as upsert_saved,
};
