//! Compact folder listing: all names live in one string arena (each name followed by its lowercase form), items
//! are small fixed-size structs and extensions are interned. No heap allocation per item.

pub mod changes;
mod extensions;
pub mod filter;
pub mod group;
mod ix;
mod natural;
pub mod sort;
pub use extensions::Extensions;
pub use ix::{ItemIx, ItemVec};
mod items;

pub use items::{
    ATTR_ARCHIVE, ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ATTR_PINNED, ATTR_READONLY, ATTR_REPARSE, ATTR_SYSTEM,
    FileItem, ItemMeta, Listing,
};
pub(crate) use items::{ATTR_OFFLINE, ATTR_RECALL_ON_DATA_ACCESS, ATTR_RECALL_ON_OPEN};
