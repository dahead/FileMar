//! The tag list of the settings: the tags in display order with their colors, the positions that give the first
//! of them a [`TagBit`], and the checks a new or renamed tag passes.

use super::item::ItemTags;
use crate::folder_colors::{PaletteColor, Rgb};
use filemar_fs::tags::{TagBit, TagId, TagName, TagNameError, TagSet};
use filemar_i18n::tr_mark;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A tag of the tag list: its name (its identity in the files) and color.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagDef {
    pub name: TagName,
    pub color: Rgb,
}

impl TagDef {
    pub fn id(&self) -> TagId {
        TagId::from(self.name.clone())
    }

    /// Whether this is the tag `tag`.
    pub fn is(&self, tag: &TagId) -> bool {
        self.name == *tag.name()
    }
}

/// The gray of the palette: the color of tags found on files but not in the list.
pub fn gray() -> Rgb {
    PaletteColor::Gray.rgb()
}

/// A tag a new installation starts with, named after what it means: four states of work and three areas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DefaultTag {
    Important,
    ToDo,
    Waiting,
    Done,
    Work,
    Private,
    Archive,
}

impl DefaultTag {
    /// The tags in the order of the list.
    const ALL: [DefaultTag; 7] = [
        DefaultTag::Important,
        DefaultTag::ToDo,
        DefaultTag::Waiting,
        DefaultTag::Done,
        DefaultTag::Work,
        DefaultTag::Private,
        DefaultTag::Archive,
    ];

    /// The id of the tag's name; the name is translated once, when the list is made.
    fn message_id(self) -> &'static str {
        match self {
            DefaultTag::Important => tr_mark!("tags.default_important"),
            DefaultTag::ToDo => tr_mark!("tags.default_to_do"),
            DefaultTag::Waiting => tr_mark!("tags.default_waiting"),
            DefaultTag::Done => tr_mark!("tags.default_done"),
            DefaultTag::Work => tr_mark!("tags.default_work"),
            DefaultTag::Private => tr_mark!("tags.default_private"),
            DefaultTag::Archive => tr_mark!("tags.default_archive"),
        }
    }

    fn color(self) -> PaletteColor {
        match self {
            DefaultTag::Important => PaletteColor::Red,
            DefaultTag::ToDo => PaletteColor::Orange,
            DefaultTag::Waiting => PaletteColor::Yellow,
            DefaultTag::Done => PaletteColor::Green,
            DefaultTag::Work => PaletteColor::Blue,
            DefaultTag::Private => PaletteColor::Purple,
            DefaultTag::Archive => PaletteColor::Gray,
        }
    }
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

/// The tags in display order, each name once.
#[derive(Clone, Debug, Default)]
pub struct TagList {
    defs: Vec<TagDef>,
    /// Entries of the stored list left out when it was read (no valid name, or a name twice); not saved.
    skipped: usize,
}

impl PartialEq for TagList {
    fn eq(&self, other: &Self) -> bool {
        self.defs == other.defs
    }
}

impl Eq for TagList {}

impl TagList {
    /// The tags of a new installation ([`DefaultTag`]), named in the UI language.
    pub fn defaults() -> TagList {
        let defs = DefaultTag::ALL
            .into_iter()
            .filter_map(|tag| {
                Some(TagDef { name: TagName::parse(filemar_i18n::t(tag.message_id())).ok()?, color: tag.color().rgb() })
            })
            .collect();
        TagList { defs, skipped: 0 }
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, TagDef> {
        self.defs.iter()
    }

    /// The tag at `position` of the list.
    pub fn nth(&self, position: usize) -> Option<&TagDef> {
        self.defs.get(position)
    }

    pub fn get(&self, tag: &TagId) -> Option<&TagDef> {
        self.defs.iter().find(|d| d.is(tag))
    }

    pub fn position(&self, tag: &TagId) -> Option<usize> {
        self.defs.iter().position(|d| d.is(tag))
    }

    /// The tag's bit; `None` when it is not in the list or beyond the first [`TagBit::COUNT`].
    pub fn bit(&self, tag: &TagId) -> Option<TagBit> {
        TagBit::at(self.position(tag)?)
    }

    /// The tags that have a bit, with it.
    pub fn shown(&self) -> impl Iterator<Item = (TagBit, &TagDef)> {
        TagBit::first(self.defs.len()).zip(&self.defs)
    }

    /// The tag with bit `bit`.
    pub fn at(&self, bit: TagBit) -> Option<&TagDef> {
        self.defs.get(bit.position())
    }

    /// The bits of `tags` (tags not in the list or without a bit have none).
    pub fn set_of(&self, tags: &ItemTags) -> TagSet {
        tags.names().filter_map(|n| self.bit(&TagId::from(n.clone()))).collect()
    }

    /// The tag's color; gray for a tag not in the list.
    pub fn color_of(&self, tag: &TagId) -> Rgb {
        self.get(tag).map_or_else(gray, |d| d.color)
    }

    /// The first palette color no tag has yet (the first one when all are taken): the color of a new tag.
    pub fn unused_color(&self) -> Rgb {
        PaletteColor::first_unused(|c| self.defs.iter().any(|d| d.color == c)).unwrap_or(PaletteColor::Red).rgb()
    }

    /// The name `typed` for the tag `old` (`None`: a new tag), or why it cannot be taken: it must be a valid name
    /// that no other tag of the list has.
    pub fn check_name(&self, old: Option<&TagId>, typed: &str) -> Result<TagName, TagNameProblem> {
        let name = TagName::parse(typed).map_err(TagNameProblem::Invalid)?;
        let taken = self.defs.iter().any(|d| d.name == name && old.is_none_or(|o| !d.is(o)));
        if taken { Err(TagNameProblem::Taken) } else { Ok(name) }
    }

    /// Adds the tags of `tags` the list does not have yet (gray, at the end, as Finder does); returns whether it
    /// added any.
    pub fn add_missing(&mut self, tags: &ItemTags) -> bool {
        let before = self.defs.len();
        for name in tags.names() {
            if !self.defs.iter().any(|d| d.name == *name) {
                self.defs.push(TagDef { name: name.clone(), color: gray() });
            }
        }
        self.defs.len() != before
    }

    /// Puts `def` in place of the tag `old` (renamed and recolored where it stands), or at the end for `None` or
    /// a tag not in the list.
    pub fn put(&mut self, old: Option<&TagId>, def: TagDef) {
        match old.and_then(|o| self.position(o)) {
            Some(pos) => self.defs[pos] = def,
            None => self.defs.push(def),
        }
    }

    /// Gives the tag another color; returns whether it is in the list.
    pub fn recolor(&mut self, tag: &TagId, color: Rgb) -> bool {
        self.defs.iter_mut().find(|d| d.is(tag)).map(|d| d.color = color).is_some()
    }

    /// Takes the tag out of the list; returns whether it was in it.
    pub fn remove(&mut self, tag: &TagId) -> bool {
        let before = self.defs.len();
        self.defs.retain(|d| !d.is(tag));
        self.defs.len() != before
    }

    /// Moves the tag at `from` to `to`; returns whether the list changed.
    pub fn move_to(&mut self, from: usize, to: usize) -> bool {
        crate::navigation::move_entry(&mut self.defs, from, to)
    }

    /// Swaps the tags at `a` and `b`; returns whether both are in the list.
    pub fn swap(&mut self, a: usize, b: usize) -> bool {
        let inside = a < self.defs.len() && b < self.defs.len();
        if inside {
            self.defs.swap(a, b);
        }
        inside
    }

    /// How many entries of the stored list were left out when it was read; counts once.
    pub fn take_skipped(&mut self) -> usize {
        std::mem::take(&mut self.skipped)
    }
}

impl<'a> IntoIterator for &'a TagList {
    type Item = &'a TagDef;
    type IntoIter = std::slice::Iter<'a, TagDef>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// A tag as the settings file keeps it.
#[derive(Serialize, Deserialize)]
struct StoredDef<N> {
    name: N,
    color: Rgb,
}

impl Serialize for TagList {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.defs.iter().map(|d| StoredDef { name: d.name.as_str(), color: d.color }))
    }
}

impl<'de> Deserialize<'de> for TagList {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let stored = Vec::<StoredDef<String>>::deserialize(d)?;
        let mut list = TagList::default();
        for def in stored {
            match TagName::parse(&def.name) {
                Ok(name) if !list.defs.iter().any(|d| d.name == name) => {
                    list.defs.push(TagDef { name, color: def.color });
                }
                _ => list.skipped += 1,
            }
        }
        Ok(list)
    }
}
