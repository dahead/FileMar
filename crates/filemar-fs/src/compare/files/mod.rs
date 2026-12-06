//! Compare files: one engine for comparing two files and for finding duplicates among many, given one by one or
//! found below folders ([`Search`]). Files are grouped by size first: a file with a size of its own is unique without
//! being read, and paths that lead to one file (hard links) count once. A size group of exactly two is compared
//! byte by byte in large blocks, stopping at the first difference (never slower than hashing: nothing more is read
//! and no hash is computed for the second file); the first file's BLAKE3 hash comes from the same pass. Larger
//! groups hash the first 64 KiB of each file, then the whole of the files still alike with BLAKE3 (cryptographic,
//! so equal hashes need no byte confirmation). No random block checks: they prove nothing and cost seeks. The work
//! checks its [`Control`] between blocks. A search of folders keeps only the duplicate groups and counts the rest.

mod collect;
mod current;
mod keep;
mod link;
mod read;
pub use current::{Presence, current};
pub use keep::{Candidate, Keep, kept};
pub use link::unlink;
pub use link::{LinkPair, link};
mod result;
mod search;

pub use read::ContentHash;
pub use result::{CompareResult, File, FileIx, GivenFiles, Group, Pairing, Scope, Search};
pub use search::compare;
