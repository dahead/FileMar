//! A tab group as a record: its name, color and collapse state and where it stood when the strip last recorded the
//! groups' places. Its invariants (an empty group is never collapsed; the place is the recorded one) are kept by
//! `TabGroups`, which hands out only shared references.

use super::tab::TabId;
use filemar_core::folder_colors::Rgb;
use filemar_core::session::GroupId;
use filemar_core::session::TabGroup;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    pub(crate) id: GroupId,
    /// `None`: an unnamed group (its chip shows only its color).
    pub(crate) name: Option<GroupName>,
    pub(crate) color: Rgb,
    pub(crate) collapsed: bool,
    /// Where the chip stood when the places were last recorded: where a group without tabs stays (a tab added to it
    /// opens there). `None`: not placed yet, at the end.
    pub(crate) slot: Option<GroupSlot>,
}

impl Group {
    pub(crate) fn new(id: GroupId, name: Option<GroupName>, color: Rgb) -> Self {
        Self { id, name, color, collapsed: false, slot: None }
    }

    /// How menus and tooltips name the group: "Work", or "Unnamed group" for a group without a name.
    pub(crate) fn label(&self) -> std::borrow::Cow<'_, str> {
        self.name.as_ref().map_or(filemar_i18n::t("tabs.unnamed_group").into(), |n| n.as_str().into())
    }
}

/// Where a group's chip stands: before the tab at index `at`, behind the tab `after` (`None`: first after the pinned
/// tabs). While `after` is open the chip follows it; when it is gone too, the chip stays at `at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroupSlot {
    pub(crate) at: usize,
    pub(crate) after: Option<TabId>,
}

/// Where a group stands now, as the strip records it: its slot and whether it has no tabs (which also expands it).
#[derive(Clone, Copy, Debug)]
pub(crate) struct GroupPlace {
    pub(crate) slot: GroupSlot,
    pub(crate) empty: bool,
}

/// A tab group's name as the user gave it: trimmed and never empty (a group without one is unnamed, `None`). Made
/// from the text of the naming dialog, the settings page, the session and other processes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GroupName(Box<str>);

impl GroupName {
    /// The name `text` gives (trimmed); `None` for a text of only blanks.
    pub(crate) fn new(text: &str) -> Option<GroupName> {
        let text = text.trim();
        (!text.is_empty()).then(|| GroupName(text.into()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// The text form of a group's name: the name, or an empty text for an unnamed group (as the session and other
    /// processes keep it).
    pub(crate) fn text(name: Option<&GroupName>) -> &str {
        name.map_or("", GroupName::as_str)
    }
}

impl fmt::Display for GroupName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A group's name in messages between processes: its text, empty for an unnamed group.
pub(crate) mod name_text {
    use super::GroupName;
    use serde::{Deserialize as _, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(name: &Option<GroupName>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(GroupName::text(name.as_ref()))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<GroupName>, D::Error> {
        String::deserialize(d).map(|text| GroupName::new(&text))
    }
}

impl From<TabGroup> for Group {
    fn from(g: TabGroup) -> Self {
        let slot = g.at.map(|at| GroupSlot { at, after: None });
        Self { collapsed: g.collapsed, slot, ..Group::new(g.id, GroupName::new(&g.name), g.color) }
    }
}

impl From<&Group> for TabGroup {
    fn from(g: &Group) -> Self {
        let name = GroupName::text(g.name.as_ref()).to_owned();
        Self { id: g.id, name, color: g.color, collapsed: g.collapsed, at: g.slot.map(|s| s.at) }
    }
}
