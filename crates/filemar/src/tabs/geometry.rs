//! The tab bar's geometry types in window points: the strip the tabs stand in, what each laid-out element is
//! ([`Item`] of a [`Kind`]) and the units dragged tabs drop between. The layout (`bar_layout`), its animation
//! (`motion`) and the drag (`drag`) share them.

use super::tab::TabId;
use filemar_core::session::GroupId;

/// The tab strip in window points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Strip {
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) top: f32,
    pub(crate) bottom: f32,
}

impl Strip {
    pub(crate) fn width(&self) -> f32 {
        self.right - self.left
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    /// Group index (into `TabGroups::all`).
    Chip(usize),
    /// Tab index.
    Tab(usize),
    /// The handle of a split view (index of its left half).
    Pair(usize),
}

/// What a laid-out element stands for, so its animation and hover follow it across frames: a tab, a group's chip,
/// or a split view's handle (known by its left half).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BarItemKey {
    Tab(TabId),
    Chip(GroupId),
    Pair(TabId),
}

impl BarItemKey {
    /// The tab whose drag carries this element along (a tab, or the left half of a split view).
    pub(crate) fn tab(self) -> Option<TabId> {
        match self {
            BarItemKey::Tab(id) | BarItemKey::Pair(id) => Some(id),
            BarItemKey::Chip(_) => None,
        }
    }
}

impl From<BarItemKey> for gpui::ElementId {
    fn from(key: BarItemKey) -> Self {
        match key {
            BarItemKey::Tab(id) => ("tab", id.get()).into(),
            BarItemKey::Pair(id) => ("pair", id.get()).into(),
            BarItemKey::Chip(id) => gpui::ElementId::Name(format!("chip-{id}").into()),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Item {
    pub(crate) kind: Kind,
    pub(crate) key: BarItemKey,
    pub(crate) unit: usize,
    pub(crate) x: f32,
    pub(crate) w: f32,
}

/// A unit the dragged tabs can be dropped before or after: a tab, a chip, or a whole group (a collapsed group, or
/// any other group while a group is dragged).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Unit {
    /// Index of its first tab among the tabs that are not dragged.
    pub(crate) first_tab: usize,
    pub(crate) kind: UnitKind,
    pub(crate) x0: f32,
    pub(crate) x1: f32,
}

/// What a [`Unit`] is; groups by their index into `TabGroups::all`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnitKind {
    /// A group's chip, or the whole group (collapsed, or while a group is dragged).
    Chip(usize),
    /// A member of an open group: a tab or a split view.
    Member(usize),
    /// A plain tab (not pinned, not a split view, no group): tabs can be dropped onto it.
    Tab(TabId),
    /// A pinned tab or a split view without a group.
    Fixed,
}

impl UnitKind {
    /// The tab dropped tabs can land on ([`UnitKind::Tab`]).
    pub(crate) fn takes_tabs(self) -> Option<TabId> {
        match self {
            UnitKind::Tab(id) => Some(id),
            UnitKind::Chip(_) | UnitKind::Member(_) | UnitKind::Fixed => None,
        }
    }

    /// The group of a member.
    pub(crate) fn member_of(self) -> Option<usize> {
        match self {
            UnitKind::Member(g) => Some(g),
            UnitKind::Chip(_) | UnitKind::Tab(_) | UnitKind::Fixed => None,
        }
    }
}
