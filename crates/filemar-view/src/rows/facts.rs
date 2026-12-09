//! What the rows' cells and group heads show beyond the views' facts ([`RowFacts`], a port): tag names, the group
//! heads' texts, and the app's own parts by type for the columns the app describes (search hits, media facts,
//! compare results). The list implements it (`ListInfo`).

use super::super::core::ListCore;
use super::super::view_host::ItemIcons;
use filemar_fs::listing::GroupLabel;
use filemar_fs::tags::TagSet;
use std::any::{Any, TypeId};

/// The facts of the rows' cells, read-only; `core` is the core of the same list.
pub trait RowFacts {
    /// The app's part of type `of`, if it has one: the app's columns read their facts through it, so neither the
    /// rows nor this port know those facts.
    fn part(&self, of: TypeId) -> Option<&dyn Any>;

    /// Writes the names of the tags of `set`, in tag list order, into `out` ("Red, Work").
    fn tag_names_into(&self, set: TagSet, out: &mut String);

    /// Writes the text of a group head into `out`: its fixed name, a tag's name, a duplicate group's title or an
    /// extension's type.
    fn group_label(&self, core: &ListCore, label: GroupLabel, icons: &mut dyn ItemIcons, out: &mut String);
}

/// The app's part of type `T` among `facts` ([`RowFacts::part`]).
pub fn part_of<T: Any>(facts: &dyn RowFacts) -> Option<&T> {
    facts.part(TypeId::of::<T>())?.downcast_ref()
}
