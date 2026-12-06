//! Comparing two folders (the two lists): every item is marked as only in its folder, newer, older, of another
//! size, or the same. Items are matched by name (case-insensitively where the platform's paths are). How files are
//! told apart is [`CompareOptions`]: by time and size (fast), by size alone, or by content, where pairs of equal size
//! are left to a byte comparison ([`Comparison::pending`], settled with [`Comparison::settle`]). Folders compare by
//! existence, or with [`CompareOptions::subfolders`] by everything below them ([`tree`]; the pairs wait in
//! [`Comparison::pending_folders`]).

mod bytes;
mod listings;
mod tree;

pub use bytes::{ByteVerdict, compare_bytes};
pub use listings::{CompareCounts, CompareMark, CompareMode, CompareOptions, Comparison, Pending, compare, counts};
pub use tree::{BytePair, FileStamp, TreeCompare};

mod files;

pub use files::{
    Candidate, CompareResult, ContentHash, File as CompareFile, Group as CompareGroup, Keep, LinkPair, Pairing,
    Presence, Search as CompareSearch, compare as compare_files, current as current_presence, kept, link, unlink,
};
