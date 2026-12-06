//! File tags (like Finder's): named, colored labels stored in the files themselves, so they travel with renames,
//! moves and copies. The stored value is the freedesktop attribute `user.xdg.tags` – tag names separated by commas –
//! on Linux an extended attribute, on Windows an NTFS alternate data stream of the same name and content
//! ([`TagStore`], implemented by the platform, which turns it into [`ItemTags`] and back). The tag list
//! ([`TagList`], in the settings) gives each tag its color and order; [`TagIndex`] remembers which files carry
//! tags, because attributes cannot be searched.

mod index;
mod item;
mod list;
mod store;

pub use index::{INDEX_FILE, TagIndex};
pub use item::{ItemTags, TagChange};
pub use list::{TagDef, TagList, TagNameProblem, gray};
pub use store::{ATTRIBUTE, Retagged, TagStore, TagWriteResult, TagsUnsupported, unsupported, write_change};
