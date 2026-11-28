//! Searching below a folder: by name (same rules as the filter box) and by content (full-text).
//!
//! Rules: hidden items only if shown; linked folders are not entered unless the [`DirReader`] allows it
//! (cloud roots); results stop at [`SearchOptions::max_results`]; cancellable at any time.

mod content;
mod scan;
pub use content::{ContentHit, content_search, content_search_where, find_in_file};
mod walk;

pub use walk::{SearchOptions, walk};
