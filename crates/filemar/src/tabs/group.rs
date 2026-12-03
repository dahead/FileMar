//! A tab group as a record: its name, color and collapse state and where it stood when the strip last recorded the
//! groups' places. Its invariants (an empty group is never collapsed; the place is the recorded one) are kept by
//! `TabGroups`, which hands out only shared references.

use super::tab::TabId;
use filemar_core::folder_colors::Rgb;
use filemar_core::session::GroupId;
use filemar_core::session::TabGroup;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    pub(crate) id: GroupId,
    pub(crate) name: String,
    pub(crate) color: Rgb,
    pub(crate) collapsed: bool,
    /// The tab the chip stood behind when the places were last recorded (`None`: first after the pinned tabs) …
    pub(crate) after: Option<TabId>,
    /// … and the index of the tab it stood before: where a group without tabs stays (a tab added to it opens there).
    pub(crate) at: usize,
}

impl Group {
    pub(crate) fn new(id: GroupId, name: String, color: Rgb) -> Self {
        Self { id, name, color, collapsed: false, after: None, at: usize::MAX }
    }
}

impl From<TabGroup> for Group {
    fn from(g: TabGroup) -> Self {
        let at = g.at.unwrap_or(usize::MAX);
        Self { collapsed: g.collapsed, at, ..Group::new(g.id, g.name, g.color) }
    }
}

impl From<&Group> for TabGroup {
    fn from(g: &Group) -> Self {
        let (id, name) = (g.id, g.name.clone());
        Self { id, name, color: g.color, collapsed: g.collapsed, at: Some(g.at) }
    }
}
