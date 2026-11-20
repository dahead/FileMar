//! Dragging tabs and groups in the tab bar. While a tab (or a group by its chip) is dragged, the other tabs slide
//! aside to show where it lands; dragging it more than [`m::TAB_DETACH_DISTANCE`] above or below the bar detaches
//! it: on release it moves to the window under the pointer or into a new window. On release in the bar it glides
//! into its slot. Esc cancels. Coordinates are window points.

use super::Tabs;
use super::bar::Strip;
use crate::theme::metrics as m;
use gpui::Point;

/// Pointer travel (points) before a press on a tab becomes a drag.
pub const DRAG_THRESHOLD: f32 = 5.0;

/// A press on a tab or chip that may become a drag.
#[derive(Clone, Debug)]
pub struct Pending {
    pub ids: Vec<u64>,
    pub group: Option<String>,
    pub origin: Point<f32>,
    /// Pointer position relative to the pressed item's left/top edge.
    pub grab: Point<f32>,
    pub width: f32,
    /// The tab shown before the press activated the pressed one (dropped on an edge of the list area, the dragged
    /// tab pairs with it).
    pub shown_before: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct Drag {
    /// Dragged tabs, in order (one tab, or all members of a group).
    pub ids: Vec<u64>,
    /// The group, when it is dragged by its chip.
    pub group: Option<String>,
    /// Pointer position relative to the ghost's left edge.
    pub grab: Point<f32>,
    pub pointer: Point<f32>,
    pub detached: bool,
    /// Width of the dragged tabs (and chip) in the bar.
    pub width: f32,
    /// [`Pending::shown_before`].
    pub shown_before: Option<u64>,
}

impl Drag {
    pub fn start(p: Pending, pointer: Point<f32>) -> Self {
        let (ids, group, grab, width, shown_before) = (p.ids, p.group, p.grab, p.width, p.shown_before);
        Drag { ids, group, grab, pointer, detached: false, width, shown_before }
    }

    /// Where the drop lands: the pointer (in the bar). The pointer, not the middle of the dragged tabs, so a wide
    /// group can go before the first tab and needs no extra distance to pass a neighbor.
    pub fn probe(&self, strip: Strip) -> f32 {
        self.pointer.x.clamp(strip.left, strip.right)
    }

    /// Left edge of the dragged tabs while they are in the bar.
    pub fn ghost_x(&self, strip: Strip) -> f32 {
        (self.pointer.x - self.grab.x).clamp(strip.left, (strip.right - self.width).max(strip.left))
    }

    /// Follows the pointer; `window` is the window's size (points). Detaches beyond the bar's reach.
    pub fn moved(&mut self, pointer: Point<f32>, strip: Strip, window: (f32, f32)) {
        self.pointer = pointer;
        let inside = pointer.x >= 0.0 && pointer.y >= 0.0 && pointer.x < window.0 && pointer.y < window.1;
        self.detached = pointer.y < strip.top - m::TAB_DETACH_DISTANCE
            || pointer.y > strip.bottom + m::TAB_DETACH_DISTANCE
            || !inside;
    }
}

/// A unit the dragged tabs can be dropped before or after: a tab, a chip, or a whole group (a collapsed group, or
/// any other group while a group is dragged).
#[derive(Clone, Copy, Debug)]
pub struct Unit {
    /// Index of its first tab among the tabs that are not dragged.
    pub first_tab: usize,
    /// Index into `Tabs::groups`.
    pub group: Option<usize>,
    /// A group chip (or a whole group).
    pub chip: bool,
    pub x0: f32,
    pub x1: f32,
}

/// Index of the gap the dragged tabs would land in, for the drop point `center`.
pub fn insertion(units: &[Unit], center: f32) -> usize {
    units.iter().position(|u| center < (u.x0 + u.x1) / 2.0).unwrap_or(units.len())
}

/// How a released drag ends.
pub enum DragEnd {
    /// Dropped in the bar (already applied).
    InBar,
    /// Released outside the bar: the tabs move to the window under the pointer, or into a new window.
    Detach { ids: Vec<u64>, pointer: Point<f32> },
    /// Every tab was dragged out: the window joins the one under the pointer.
    MergeWindow(Point<f32>),
}

impl Tabs {
    /// Ends the drag at release.
    pub fn release_drag(&mut self) -> Option<DragEnd> {
        let drag = self.bar.drag.take()?;
        if drag.detached {
            // Dragged tabs that closed meanwhile (another window's command) are left out: only the tabs still here
            // decide whether the whole window was dragged out.
            let ids: Vec<u64> = drag.ids.iter().copied().filter(|&id| self.position_of(id).is_some()).collect();
            if ids.is_empty() {
                return Some(DragEnd::InBar);
            }
            if ids.len() >= self.tabs.len() {
                return Some(DragEnd::MergeWindow(drag.pointer));
            }
            return Some(DragEnd::Detach { ids, pointer: drag.pointer });
        }
        drop_in_bar(self, &drag);
        Some(DragEnd::InBar)
    }

    /// Tabs from another window hover at window x `x` (`count` tabs): the bar opens a gap there. `None` ends it.
    pub fn set_incoming(&mut self, hover: Option<(f32, usize)>) {
        self.bar.incoming = hover;
    }

    /// Pointer and number of tabs of a drag outside the bar.
    pub fn detached_drag(&self) -> Option<(Point<f32>, usize)> {
        self.bar.drag.as_ref().filter(|d| d.detached).map(|d| (d.pointer, d.ids.len()))
    }
}

/// Moves the dragged tabs to the gap under the pointer; a single tab or a split view joins or leaves groups by where
/// it lands. A half dragged alone leaves its split view, unless it is dropped back where it was. Dragged tabs that
/// closed meanwhile (another window's command) are left out; with none left the drop does nothing.
fn drop_in_bar(tabs: &mut Tabs, drag: &Drag) {
    let ids: Vec<u64> = drag.ids.iter().copied().filter(|&id| tabs.position_of(id).is_some()).collect();
    let Some(&first) = ids.first() else { return };
    let active_id = tabs.active_tab().id;
    let units = std::mem::take(&mut tabs.bar.units);
    let probe = drag.probe(tabs.bar.strip);
    let k = insertion(&units, probe);
    let remaining = tabs.tabs.len().saturating_sub(ids.len());
    let to = units.get(k).map_or(remaining, |u| u.first_tab);
    let group = if drag.group.is_some() {
        None
    } else {
        target_group(tabs, first, ids.len(), &units, k, probe).map(str::to_owned)
    };
    tabs.bar.units = units;
    // A half dragged alone: (its other half, whether it was the left one).
    let half = match ids.as_slice() {
        [id] if drag.group.is_none() => tabs.position_of(*id).and_then(|i| {
            let other = tabs.partner(i)?;
            Some((tabs.tabs[other].id, i < other))
        }),
        _ => None,
    };
    if let Some(i) = half.and_then(|_| tabs.position_of(first)) {
        tabs.separate(i);
    }
    tabs.move_tabs(&ids, to);
    if let Some((other, was_left)) = half {
        rejoin_if_back(tabs, first, other, was_left);
    }
    if drag.group.is_none()
        && let Some(i) = tabs.position_of(first)
    {
        tabs.tabs[i].group = group;
    }
    tabs.normalize();
    // The dragged tab is shown; of a dragged split view, the half that was focused (else its left half).
    let shown = if ids.contains(&active_id) { active_id } else { first };
    if drag.group.is_none()
        && let Some(i) = tabs.position_of(shown)
    {
        tabs.activate(i);
    }
}

/// A half dropped back beside its other half, on the same side: the split view stays.
fn rejoin_if_back(tabs: &mut Tabs, id: u64, other: u64, was_left: bool) {
    let (Some(i), Some(j)) = (tabs.position_of(id), tabs.position_of(other)) else { return };
    let back = if was_left { j == i + 1 } else { i == j + 1 };
    let free = tabs.tabs[i].split.is_none() && tabs.tabs[j].split.is_none();
    if back && free && tabs.tabs[i].group == tabs.tabs[j].group {
        tabs.tabs[i].split = Some(other);
        tabs.tabs[j].split = Some(id);
    }
}

/// The group a single dragged tab `id` (or the split view it is the left half of: `count` 2) belongs to when dropped
/// into gap `k` with the pointer at x `probe`: dropped onto a member of an open group (anywhere over it, also its right
/// half, like Firefox), between members or right behind an open group's chip it joins that group; anywhere else –
/// also right behind its own group – it leaves its group (the only tabs of a group take the group along). So a group
/// never holds a foreign tab, and a tab lands either inside a group as a member or before / after it.
pub fn target_group<'a>(
    tabs: &'a Tabs,
    id: u64,
    count: usize,
    units: &[Unit],
    k: usize,
    probe: f32,
) -> Option<&'a str> {
    let own = tabs.position_of(id).and_then(|i| tabs.tabs[i].group.as_deref());
    let alone = own.is_some_and(|g| tabs.group_span(g).len() == count);
    let left = k.checked_sub(1).and_then(|i| units.get(i));
    let right = units.get(k);
    let id_of = |g: Option<usize>| g.and_then(|g| tabs.groups.get(g)).map(|g| g.id.as_str());
    if let Some(over) = units.iter().find(|u| !u.chip && u.group.is_some() && (u.x0..u.x1).contains(&probe)) {
        return id_of(over.group);
    }
    match (left, right) {
        (_, Some(r)) if !r.chip && r.group.is_some() => id_of(r.group),
        (Some(l), _) if l.chip && l.group.is_some() && !is_collapsed(tabs, l.group) => id_of(l.group),
        _ if alone => own,
        _ => None,
    }
}

fn is_collapsed(tabs: &Tabs, group: Option<usize>) -> bool {
    group.and_then(|g| tabs.groups.get(g)).is_some_and(|g| g.collapsed)
}
