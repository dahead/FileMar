//! `ItemTags`: the tags an item carries, read from its stored value once where the store reads it and written back
//! there; `TagChange`: what tagging, renaming or deleting a tag does to them.

use filemar_fs::tags::{TagId, TagName};

/// The tags of one item in stored order, without duplicates; empty when it carries none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ItemTags(Vec<TagName>);

impl ItemTags {
    /// The tags of a stored value: names separated by commas. Names that are no valid [`TagName`] and repeated
    /// ones are left out.
    pub fn parse(stored: &str) -> ItemTags {
        ItemTags::of(stored.split(',').filter_map(|n| TagName::parse(n).ok()))
    }

    /// The tags named `given`, repeated ones left out.
    pub fn of(given: impl IntoIterator<Item = TagName>) -> ItemTags {
        let mut names: Vec<TagName> = Vec::new();
        for name in given {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        ItemTags(names)
    }

    /// The stored value; `None` when the item carries no tags (the value is removed).
    pub fn stored(&self) -> Option<String> {
        (!self.0.is_empty()).then(|| self.0.iter().map(TagName::as_str).collect::<Vec<_>>().join(","))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The names in stored order.
    pub fn names(&self) -> impl Iterator<Item = &TagName> {
        self.0.iter()
    }

    pub fn contains(&self, tag: &TagId) -> bool {
        self.0.contains(tag.name())
    }

    /// The tags after `change`; the order of the others stays, a renamed tag keeps its place (or goes when the
    /// new name is there already).
    #[must_use]
    pub fn changed(&self, change: &TagChange) -> ItemTags {
        let mut out = self.clone();
        match change {
            TagChange::Add(tag) if !self.contains(tag) => out.0.push(tag.name().clone()),
            TagChange::Add(_) => {}
            TagChange::Remove(tag) => out.0.retain(|n| n != tag.name()),
            TagChange::Toggle(tag) if self.contains(tag) => out.0.retain(|n| n != tag.name()),
            TagChange::Toggle(tag) => out.0.push(tag.name().clone()),
            TagChange::Rename { from, to } => {
                if let Some(pos) = self.0.iter().position(|n| n == from.name()) {
                    if self.contains(to) {
                        out.0.remove(pos);
                    } else {
                        out.0[pos] = to.name().clone();
                    }
                }
            }
        }
        out
    }
}

/// A change of the tags of items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagChange {
    /// The tag is put on the items.
    Add(TagId),
    /// The tag is taken off them.
    Remove(TagId),
    /// The tag is taken off each item carrying it and put on each other one (one item's tags, toggled where its
    /// tags are read).
    Toggle(TagId),
    /// The tag gets another name in every item carrying it.
    Rename { from: TagId, to: TagId },
}
