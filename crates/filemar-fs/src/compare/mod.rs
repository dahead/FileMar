//! Comparing two folders (the two lists): every item is marked as only in its folder, newer, older, of another
//! size, or the same. Items are matched by name (case-insensitively where the platform's paths are). How files are
//! told apart is [`CompareOptions`]: by time and size (fast), by size alone, or by content, where pairs of equal size
//! are left to a byte comparison ([`Pending::files`], settled with [`Comparison::settle`]). Folders compare by
//! existence, or with [`CompareOptions::subfolders`] by everything below them ([`TreeCompare`]; the pairs wait in
//! [`Pending::folders`]). The two sides of a comparison are [`Sides`].

mod bytes;
mod listings;
mod sides;
mod tree;

pub use bytes::{ByteVerdict, compare_bytes};
pub use listings::{
    CompareCounts, CompareMark, CompareMode, CompareOptions, Comparison, Pending, Verdict, compare, counts,
};
pub use sides::Sides;
pub use tree::{BytePair, FolderVerdict, PairStamp, RelPath, Times, TreeCompare};

mod files;

pub use files::{
    Candidate, CompareResult, ContentHash, File as CompareFile, FileIx, GivenFiles, Group as CompareGroup, Keep,
    LinkPair, Pairing, Presence, Scope as CompareScope, Search as CompareSearch, compare as compare_files,
    current as current_presence, kept, link, unlink,
};
