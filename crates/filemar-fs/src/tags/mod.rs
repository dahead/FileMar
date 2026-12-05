//! Tags as values of the file system domain: a tag's name and identity, and the set of tags an item carries, by
//! position in the tag list (the list itself, its colors and the stored form are the application model's).

mod name;
mod set;

pub use name::{TagId, TagName, TagNameError};
pub use set::{TagBit, TagSet};
