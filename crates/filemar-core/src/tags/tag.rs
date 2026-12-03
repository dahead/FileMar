//! Tags: the values stored with a file, the tag list, masks, and the store port.

use crate::folder_colors::{PaletteColor, Rgb};
use filemar_fs::tags::{TagName, TagNameError};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

/// Name of the extended attribute (Linux) and of the alternate data stream (Windows) holding an item's tags.
pub const ATTRIBUTE: &str = "user.xdg.tags";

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
    PaletteColor::Gray.rgb()
}

/// The first palette color no tag of `defs` has yet (the first one when all are taken): the color of a new tag.
pub fn unused_color(defs: &[TagDef]) -> Rgb {
    PaletteColor::first_unused(|c| defs.iter().any(|d| d.color == c)).unwrap_or(PaletteColor::Red).rgb()
}

/// Finder's seven color tags, named after their color in the UI language.
pub fn defaults() -> Vec<TagDef> {
    use PaletteColor::{Blue, Gray, Green, Orange, Purple, Red, Yellow};
    [Red, Orange, Yellow, Green, Blue, Purple, Gray]
        .into_iter()
        .map(|c| TagDef { name: filemar_i18n::t(c.message_id()).to_owned(), color: c.rgb() })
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

/// Whether a tag is put on items or taken off them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagChange {
    Add,
    Remove,
}

/// `value` with the tag `name` added or removed; `None` when no tag is left (the attribute is removed). Duplicates
/// and empty names are dropped; the order of the other tags stays.
pub fn edit(value: Option<&str>, name: &str, change: TagChange) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for n in names(value.unwrap_or("")) {
        let keep = match change {
            TagChange::Add => true,
            TagChange::Remove => n != name,
        };
        if keep && !out.contains(&n) {
            out.push(n);
        }
    }
    if change == TagChange::Add && !out.contains(&name) {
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

/// Why a typed name cannot be taken for a tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagNameProblem {
    Invalid(TagNameError),
    /// Another tag of the list has the name.
    Taken,
}

impl TagNameProblem {
    /// The problem in the UI language.
    pub fn message(self) -> &'static str {
        match self {
            TagNameProblem::Invalid(e) => e.message(),
            TagNameProblem::Taken => filemar_i18n::t("tags.name_taken"),
        }
    }
}

/// The name `typed` for the tag `old` of `list` (`None`: a new tag), or why it cannot be taken: it must be a valid
/// name that no other tag of the list has.
pub fn check_name(list: &[TagDef], old: Option<&str>, typed: &str) -> Result<TagName, TagNameProblem> {
    let name = TagName::parse(typed).map_err(TagNameProblem::Invalid)?;
    let taken = list.iter().any(|d| d.name == name.as_str() && Some(d.name.as_str()) != old);
    if taken { Err(TagNameProblem::Taken) } else { Ok(name) }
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
        if position(list, n).is_none() && TagName::parse(n).is_ok() {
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
    io::Error::new(io::ErrorKind::Unsupported, filemar_i18n::t("tags.not_supported"))
}
