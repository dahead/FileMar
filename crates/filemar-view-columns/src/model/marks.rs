//! What a side column marks on its items besides their icons ([`ItemMarks`]): the user's favorites, each with the
//! name its folder lists it under, and the tag list that turns an item's tags into the bits whose colors its dots
//! show; taken from the settings once per change.

use filemar_core::navigation::{FavoriteList, FavoriteTarget};
use filemar_core::tags::{ItemTags, TagList};
use filemar_fs::path::{PathCase, Place};
use filemar_fs::tags::TagSet;
use std::ffi::{OsStr, OsString};

/// One favorite and the name its folder lists it under.
struct Named {
    name: OsString,
    target: FavoriteTarget,
}

#[derive(Default)]
pub(crate) struct ItemMarks {
    /// The favorites that a folder lists by name (a drive's root and a virtual place are no item of a column).
    favorites: Vec<Named>,
    tags: TagList,
}

impl ItemMarks {
    pub(crate) fn new(favorites: &FavoriteList, tags: &TagList) -> ItemMarks {
        let favorites = favorites
            .iter()
            .filter_map(|f| Some(Named { name: f.target().name()?.to_os_string(), target: f.target().clone() }))
            .collect();
        ItemMarks { favorites, tags: tags.clone() }
    }

    /// Whether the item `name` of `folder` (a folder: `is_dir`) is one of the favorites, with paths compared as
    /// `case` says. Its path is built only when a favorite has its name.
    pub(crate) fn is_favorite(&self, folder: &Place, name: &OsStr, is_dir: bool, case: PathCase) -> bool {
        let mut named = self.favorites.iter().filter(|f| case.os_eq(&f.name, name)).peekable();
        if named.peek().is_none() {
            return false;
        }
        let Some(item) = folder.entry(name) else { return false };
        let target = match is_dir {
            true => FavoriteTarget::Folder(item),
            false => match item.item_path() {
                Some(path) => FavoriteTarget::File(path),
                None => return false,
            },
        };
        named.any(|f| f.target.same(&target, case))
    }

    /// The bits of `tags` in the tag list, which pick the colors of the item's dots.
    pub(crate) fn tag_set(&self, tags: &ItemTags) -> TagSet {
        self.tags.set_of(tags)
    }
}
