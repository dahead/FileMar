//! Dragging tabs and groups in the tab bar. While a tab (or a group by its chip) is dragged, the other tabs slide
//! aside to show where it lands; dragging it more than [`m::TAB_DETACH_DISTANCE`] above or below the bar detaches
//! it: on release it moves to the window under the pointer or into a new window. Released in the bar, the drag
//! becomes a [`DropRequest`] that `Tabs` runs, and the tabs glide into their slots. Esc cancels. Coordinates are
//! window points.

use super::geometry::{Strip, Unit, UnitKind};
use super::split::{Half, SplitViews};
use super::strip::TabStrip;
use super::tab::TabId;
use filemar_core::session::GroupId;
use filemar_ui_base::theme::metrics as m;
use gpui::{Point, Size};

/// Pointer travel (points) before a press on a tab becomes a drag.
pub(crate) const DRAG_THRESHOLD: f32 = 5.0;

/// A press on a tab or chip that may become a drag.
#[derive(Clone, Debug)]
pub(crate) struct Pending {
    pub(crate) ids: Vec<TabId>,
    pub(crate) group: Option<GroupId>,
    pub(crate) origin: Point<f32>,
    /// Pointer position relative to the pressed item's left/top edge.
    pub(crate) grab: Point<f32>,
    pub(crate) width: f32,
    /// The tab shown before the press activated the pressed one (dropped on an edge of the list area, the dragged
    /// tab pairs with it).
    pub(crate) shown_before: Option<TabId>,
}

#[derive(Clone, Debug)]
pub(crate) struct Drag {
    /// Dragged tabs, in order (one tab, or all members of a group).
    ids: Vec<TabId>,
    /// The group, when it is dragged by its chip.
    group: Option<GroupId>,
    /// Pointer position relative to the ghost's left edge.
    grab: Point<f32>,
    pointer: Point<f32>,
    detached: bool,
    /// Width of the dragged tabs (and chip) in the bar.
    width: f32,
    /// [`Pending::shown_before`].
    shown_before: Option<TabId>,
}

impl Drag {
    pub(crate) fn start(p: Pending, pointer: Point<f32>) -> Self {
        let (ids, group, grab, width, shown_before) = (p.ids, p.group, p.grab, p.width, p.shown_before);
        Drag { ids, group, grab, pointer, detached: false, width, shown_before }
    }

    pub(crate) fn ids(&self) -> &[TabId] {
        &self.ids
    }

    pub(crate) fn group(&self) -> Option<&GroupId> {
        self.group.as_ref()
    }

    pub(crate) fn grab(&self) -> Point<f32> {
        self.grab
    }

    pub(crate) fn pointer(&self) -> Point<f32> {
        self.pointer
    }

    /// Outside the bar's reach: released, the tabs leave the bar.
    pub(crate) fn detached(&self) -> bool {
        self.detached
    }

    pub(crate) fn width(&self) -> f32 {
        self.width
    }

    pub(crate) fn shown_before(&self) -> Option<TabId> {
        self.shown_before
    }

    /// Where the drop lands: the pointer (in the bar). The pointer, not the middle of the dragged tabs, so a wide
    /// group can go before the first tab and needs no extra distance to pass a neighbor.
    pub(crate) fn probe(&self, strip: Strip) -> f32 {
        self.pointer.x.clamp(strip.left, strip.right)
    }

    /// Left edge of the dragged tabs while they are in the bar.
    pub(crate) fn ghost_x(&self, strip: Strip) -> f32 {
        (self.pointer.x - self.grab.x).clamp(strip.left, (strip.right - self.width).max(strip.left))
    }

    /// Follows the pointer; `window` is the window's size (points). Detaches beyond the bar's reach.
    pub(crate) fn moved(&mut self, pointer: Point<f32>, strip: Strip, window: Size<f32>) {
        self.pointer = pointer;
        let inside = pointer.x >= 0.0 && pointer.y >= 0.0 && pointer.x < window.width && pointer.y < window.height;
        self.detached = pointer.y < strip.top - m::TAB_DETACH_DISTANCE
            || pointer.y > strip.bottom + m::TAB_DETACH_DISTANCE
            || !inside;
    }
}

/// Index of the gap the dragged tabs would land in, for the drop point `center`.
pub(crate) fn insertion(units: &[Unit], center: f32) -> usize {
    units.iter().position(|u| center < (u.x0 + u.x1) / 2.0).unwrap_or(units.len())
}

/// The tab dragged tabs are dropped onto, like in Firefox: the pointer over the middle half of a tab without a group.
/// Near its edges they go before or after it instead; group members always just make room (dropped between them,
/// the tabs join the group).
pub(crate) fn onto(units: &[Unit], probe: f32) -> Option<TabId> {
    let over = units.iter().find(|u| {
        let edge = (u.x1 - u.x0) / 4.0;
        probe >= u.x0 + edge && probe <= u.x1 - edge
    });
    over.and_then(|u| u.kind.takes_tabs())
}

/// How a released drag ends, for the window.
pub(crate) enum DragEnd {
    /// Dropped in the bar (already applied).
    InBar,
    /// Dropped onto a tab without a group: both are in this new group (already applied; it gets its name next).
    NewGroup(GroupId),
    /// Released outside the bar: the tabs move to the window under the pointer, or into a new window.
    Detach { ids: Vec<TabId>, pointer: Point<f32> },
    /// Every tab was dragged out: the window joins the one under the pointer.
    MergeWindow(Point<f32>),
}

/// What the bar hands on at a release.
pub(crate) enum DragFinish {
    /// Released in the bar: `Tabs` moves the tabs as asked.
    Drop(DropRequest),
    /// Released outside the bar ([`DragEnd::Detach`], [`DragEnd::MergeWindow`]), or nothing left to move
    /// ([`DragEnd::InBar`]).
    End(DragEnd),
}

/// Tabs dropped in the bar: what the strip and the split views do with them. `ids` are the dragged tabs still open,
/// in order (never empty).
pub(crate) enum DropRequest {
    /// A group dragged by its chip to slot `to` among the tabs that were not dragged: it keeps its members, and the
    /// shown tab stays.
    Group { ids: Vec<TabId>, to: usize },
    /// Dropped onto tab `target`: they form a new group with it.
    Onto { ids: Vec<TabId>, target: TabId, half: Option<DraggedHalf> },
    /// Dropped into slot `to` among the tabs that were not dragged, the first tab in `group` ([`target_group`]).
    Between { ids: Vec<TabId>, to: usize, group: Option<GroupId>, half: Option<DraggedHalf> },
}

/// A half of a split view dragged alone: it leaves its split view, unless it is dropped back where it was.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DraggedHalf {
    /// Its other half.
    pub(crate) other: TabId,
    /// The half it was.
    pub(crate) was: Half,
}

/// The request for `drag` released in the bar laid out as `units` in `strip`; `None` when none of its tabs is still
/// open (another window's command closed them).
pub(crate) fn drop_request(
    drag: &Drag,
    tabs: &TabStrip,
    pairs: &SplitViews,
    units: &[Unit],
    strip: Strip,
) -> Option<DropRequest> {
    let ids: Vec<TabId> = drag.ids.iter().copied().filter(|&id| tabs.position_of(id).is_some()).collect();
    let &first = ids.first()?;
    let probe = drag.probe(strip);
    let k = insertion(units, probe);
    let remaining = tabs.tabs().len().saturating_sub(ids.len());
    let to = units.get(k).map_or(remaining, |u| u.first_tab);
    if drag.group.is_some() {
        return Some(DropRequest::Group { ids, to });
    }
    let half = match ids.as_slice() {
        [id] => tabs.position_of(*id).and_then(|i| {
            let other = pairs.partner(tabs.tabs(), i)?;
            Some(DraggedHalf { other: tabs.tabs()[other].id(), was: pairs.half_of(tabs.tabs(), i)? })
        }),
        _ => None,
    };
    if let Some(target) = onto(units, probe) {
        return Some(DropRequest::Onto { ids, target, half });
    }
    let group = target_group(tabs, first, ids.len(), units, k, probe).cloned();
    Some(DropRequest::Between { ids, to, group, half })
}

/// The group a single dragged tab `id` (or the split view it is the left half of: `count` 2) belongs to when dropped
/// into gap `k` with the pointer at x `probe`: dropped onto a member of an open group (anywhere over it, also its right
/// half, like Firefox), between members or right behind an open group's chip it joins that group; anywhere else –
/// also right behind its own group – it leaves its group (the only tabs of a group take the group along). So a group
/// never holds a foreign tab, and a tab lands either inside a group as a member or before / after it.
pub(crate) fn target_group<'a>(
    tabs: &'a TabStrip,
    id: TabId,
    count: usize,
    units: &[Unit],
    k: usize,
    probe: f32,
) -> Option<&'a GroupId> {
    let own = tabs.position_of(id).and_then(|i| tabs.tabs()[i].group());
    let alone = own.is_some_and(|g| tabs.group_span(g).len() == count);
    let left = k.checked_sub(1).and_then(|i| units.get(i));
    let right = units.get(k);
    let groups = tabs.groups().all();
    let id_of = |g: usize| groups.get(g).map(|g| &g.id);
    let open = |g: usize| groups.get(g).is_some_and(|g| !g.collapsed);
    if let Some(g) = units.iter().find(|u| (u.x0..u.x1).contains(&probe)).and_then(|u| u.kind.member_of()) {
        return id_of(g);
    }
    match (left.map(|u| u.kind), right.map(|u| u.kind)) {
        (_, Some(UnitKind::Member(g))) => id_of(g),
        (Some(UnitKind::Chip(g)), _) if open(g) => id_of(g),
        _ if alone => own,
        _ => None,
    }
}
