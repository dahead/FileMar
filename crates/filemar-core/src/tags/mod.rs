//! File tags (like Finder's): named, colored labels stored in the files themselves, so they travel with renames,
//! moves and copies. The stored value is the freedesktop attribute `user.xdg.tags` – tag names separated by commas –
//! on Linux an extended attribute, on Windows an NTFS alternate data stream of the same name and content
//! ([`TagStore`], implemented by the platform). The tag list ([`TagDef`], in the settings) gives each name its color
//! and order; [`index::TagIndex`] remembers which files carry tags, because attributes cannot be searched.

mod index;
mod tag;

pub use index::{INDEX_FILE, TagIndex};
pub use tag::{
    ATTRIBUTE, MAX_SHOWN, TagChange, TagDef, TagMask, TagNameProblem, TagStore, add_missing, check_name, defaults,
    edit, gray, has, mask, names, position, renamed, unsupported, unused_color,
};
