//! What the rows' cells and group heads show beyond the views' facts ([`RowFacts`], a port): tag names, the groups
//! of the shown order ([`ShownGroups`]) and their heads' texts, and the app's own parts by type for the columns the app describes (search hits, media facts,
//! compare results). The list implements it (`ListInfo`).

use super::super::core::ListCore;
use super::super::layout::GroupStarts;
use super::super::view_host::ItemIcons;
use filemar_fs::listing::{self, GroupBy, GroupLabel};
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

    /// The groups of the shown order ("Group by"): none while it is not grouped, which it is only for the views
    /// that show groups.
    fn groups(&self) -> ShownGroups<'_>;
}

/// The groups of the list's shown order, as a view lays them out and paints their heads.
#[derive(Clone, Copy)]
pub struct ShownGroups<'a> {
    /// "Group by" of the list's look, also while the shown view passes it.
    pub by: GroupBy,
    /// The groups' heads, in display order.
    pub heads: &'a [listing::GroupHead],
    /// Where each group starts in the shown order.
    pub starts: &'a GroupStarts,
}

/// The app's part of type `T` among `facts` ([`RowFacts::part`]).
pub fn part_of<T: Any>(facts: &dyn RowFacts) -> Option<&T> {
    facts.part(TypeId::of::<T>())?.downcast_ref()
}
