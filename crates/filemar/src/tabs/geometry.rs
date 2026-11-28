//! The tab bar's geometry types in window points: the strip the tabs stand in, what each laid-out element is
//! ([`Item`] of a [`Kind`]) and the units dragged tabs drop between. The layout (`bar_layout`), its animation
//! (`motion`) and the drag (`drag`) share them.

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

#[derive(Clone, Copy, Debug)]
pub(crate) struct Item {
    pub(crate) kind: Kind,
    pub(crate) key: u64,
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
    /// Index into `TabGroups::all`.
    pub(crate) group: Option<usize>,
    /// A group chip (or a whole group).
    pub(crate) chip: bool,
    /// The one tab of a plain tab unit (not pinned, not a split view, no group): tabs can be dropped onto it.
    pub(crate) tab: Option<u64>,
    pub(crate) x0: f32,
    pub(crate) x1: f32,
}
