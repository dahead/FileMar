//! File tags (like Finder's): named, colored labels stored in the files themselves, so they travel with renames,
//! moves and copies. The stored value is the freedesktop attribute `user.xdg.tags` – tag names separated by commas –
//! on Linux an extended attribute, on Windows an NTFS alternate data stream of the same name and content
//! ([`TagStore`], implemented by the platform). The tag list ([`TagDef`], in the settings) gives each name its color
//! and order; [`index::TagIndex`] remembers which files carry tags, because attributes cannot be searched.

pub mod index;
#[cfg(test)]
mod tests;

use crate::folder_colors::{PALETTE, Rgb};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Name of the extended attribute (Linux) and of the alternate data stream (Windows) holding an item's tags.
pub const ATTRIBUTE: &str = "user.xdg.tags";

/// Longest tag name in bytes.
pub const MAX_NAME: usize = 255;

/// At most this many tags of the list get a bit in a [`TagMask`] (and so show in the lists).
pub const MAX_SHOWN: usize = 64;

/// The tags of an item as bits by their position in the tag list.
pub type TagMask = u64;

/// A tag of the tag list: its name (its identity in the files) and color.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagDef {
    pub name: String,
    pub color: Rgb,
}

/// The gray of the palette: the color of tags found on files but not in the list.
pub fn gray() -> Rgb {
    PALETTE[8].1
}

/// Finder's seven color tags, named after their color in the UI language: red, orange, yellow, green, blue,
/// purple, gray (indices into [`PALETTE`]).
pub fn defaults() -> Vec<TagDef> {
    [0, 1, 2, 3, 5, 6, 8]
        .into_iter()
        .map(|i| TagDef { name: crate::i18n::t(PALETTE[i].0).to_owned(), color: PALETTE[i].1 })
        .collect()
}

/// The tag names of a stored value, in stored order, trimmed, without empty ones.
pub fn names(value: &str) -> impl Iterator<Item = &str> {
    value.split(',').map(str::trim).filter(|n| !n.is_empty())
}

/// Whether the stored `value` carries the tag `name`.
pub fn has(value: &str, name: &str) -> bool {
    names(value).any(|n| n == name)
}

/// `value` with the tag `name` added (`on`) or removed; `None` when no tag is left (the attribute is removed).
/// Duplicates and empty names are dropped; the order of the other tags stays.
pub fn edit(value: Option<&str>, name: &str, on: bool) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for n in names(value.unwrap_or("")) {
        if (on || n != name) && !out.contains(&n) {
            out.push(n);
        }
    }
    if on && !out.contains(&name) {
        out.push(name);
    }
    join(&out)
}

/// `value` with the tag `old` renamed to `new` (dropped where `new` is there already); `None` when `value` does
/// not carry `old`.
pub fn renamed(value: &str, old: &str, new: &str) -> Option<String> {
    if !has(value, old) {
        return None;
    }
    let mut out: Vec<&str> = Vec::new();
    for n in names(value).map(|n| if n == old { new } else { n }) {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    Some(join(&out).unwrap_or_default())
}

fn join(names: &[&str]) -> Option<String> {
    (!names.is_empty()).then(|| names.join(","))
}

/// Why `name` cannot be a tag name (a message id), or `None` when it can: not empty, no comma (the separator), no
/// line break, at most [`MAX_NAME`] bytes.
pub fn invalid_name(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        Some(crate::tr_mark!("tags.name_empty"))
    } else if name.contains([',', '\n', '\r']) {
        Some(crate::tr_mark!("tags.name_comma"))
    } else if name.len() > MAX_NAME {
        Some(crate::tr_mark!("tags.name_long"))
    } else {
        None
    }
}

/// The position of the tag `name` in `list`.
pub fn position(list: &[TagDef], name: &str) -> Option<usize> {
    list.iter().position(|t| t.name == name)
}

/// The bits of `value`'s tags by their position in `list` (tags beyond [`MAX_SHOWN`] or not in it have none).
pub fn mask(list: &[TagDef], value: &str) -> TagMask {
    names(value).filter_map(|n| position(list, n)).filter(|&i| i < MAX_SHOWN).fold(0, |m, i| m | (1 << i))
}

/// Adds the tags of `value` that `list` does not have yet (gray, at the end, as Finder does); returns whether it
/// added any.
pub fn add_missing(list: &mut Vec<TagDef>, value: &str) -> bool {
    let before = list.len();
    for n in names(value) {
        if position(list, n).is_none() && invalid_name(n).is_none() {
            list.push(TagDef { name: n.to_owned(), color: gray() });
        }
    }
    list.len() != before
}

/// Reads and writes an item's stored tags (the platform: Linux extended attribute, Windows alternate data stream).
/// A file system that cannot hold them fails with `ErrorKind::Unsupported` and [`unsupported`]'s message.
pub trait TagStore: Send + Sync {
    /// The stored value; `None` when the item carries no tags.
    fn read(&self, path: &Path) -> io::Result<Option<String>>;
    /// Stores `value`; `None` (or an empty value) removes the attribute.
    fn write(&self, path: &Path, value: Option<&str>) -> io::Result<()>;
}

/// The error of a file system that cannot hold tags.
pub fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, crate::i18n::t("tags.not_supported"))
}

/// For platforms and places without tags: reads nothing, every write fails.
pub struct NoTags;

impl TagStore for NoTags {
    fn read(&self, _path: &Path) -> io::Result<Option<String>> {
        Ok(None)
    }

    fn write(&self, _path: &Path, _value: Option<&str>) -> io::Result<()> {
        Err(unsupported())
    }
}

/// Tags kept in memory by path (tests and the self-test).
#[derive(Default)]
pub struct MemoryTags {
    values: Mutex<HashMap<PathBuf, String>>,
}

impl TagStore for MemoryTags {
    fn read(&self, path: &Path) -> io::Result<Option<String>> {
        Ok(self.values.lock().unwrap_or_else(|e| e.into_inner()).get(path).cloned())
    }

    fn write(&self, path: &Path, value: Option<&str>) -> io::Result<()> {
        let mut values = self.values.lock().unwrap_or_else(|e| e.into_inner());
        match value.filter(|v| !v.is_empty()) {
            Some(v) => values.insert(path.to_owned(), v.to_owned()),
            None => values.remove(path),
        };
        Ok(())
    }
}
