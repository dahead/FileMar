//! Dragging tabs and groups in the tab bar. While a tab (or a group by its chip) is dragged, the other tabs slide
//! aside to show where it lands; dragging it more than [`m::TAB_DETACH_DISTANCE`] above or below the bar detaches
//! it: on release it moves to the window under the pointer or into a new window. On release in the bar it glides
//! into its slot. Esc cancels.

use super::Tabs;
use super::bar::BarAction;
use crate::theme::metrics as m;
use egui::{Pos2, Rect, Vec2};

pub(super) struct Drag {
    /// Dragged tabs, in order (one tab, or all members of a group).
    pub ids: Vec<u64>,
    /// The group, when it is dragged by its chip.
    pub group: Option<String>,
    /// Pointer position relative to the ghost's left edge.
    pub grab: Vec2,
    pub pointer: Pos2,
    pub detached: bool,
    /// Width of the dragged tabs (and chip) in the bar.
    pub width: f32,
    /// The pointer left the window once (reported with [`BarAction::LeftWindow`]).
    pub left_window: bool,
    /// The system carries the drag (Wayland): the window sees no pointer until it ends.
    pub native: bool,
}

impl Drag {
    /// Where the drop lands: the pointer (in the bar). The pointer, not the middle of the dragged tabs, so a wide
    /// group can go before the first tab and needs no extra distance to pass a neighbor.
    pub fn probe(&self, strip: Rect) -> f32 {
        self.pointer.x.clamp(strip.left(), strip.right())
    }

    /// Left edge of the dragged tabs while they are in the bar.
    pub fn ghost_x(&self, strip: Rect) -> f32 {
        (self.pointer.x - self.grab.x).clamp(strip.left(), (strip.right() - self.width).max(strip.left()))
    }
}

/// A unit the dragged tabs can be dropped before or after: a tab, a chip, or a whole group (a collapsed group, or
/// any other group while a group is dragged).
#[derive(Clone, Copy)]
pub(super) struct Unit {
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
pub(super) fn insertion(units: &[Unit], center: f32) -> usize {
    units.iter().position(|u| center < (u.x0 + u.x1) / 2.0).unwrap_or(units.len())
}

/// Updates the drag with the pointer; on release applies the drop (or reports it to the window).
pub(super) fn update(tabs: &mut Tabs, ctx: &egui::Context, strip: Rect, out: &mut Vec<BarAction>) {
    let Some(drag) = &mut tabs.bar.drag else { return };
    if drag.native {
        return; // the runner ends it (drop on a window, or nowhere)
    }
    let (pointer, down, escape) =
        ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.key_pressed(egui::Key::Escape)));
    if let Some(p) = pointer {
        drag.pointer = p;
    }
    let screen = ctx.content_rect();
    let p = drag.pointer;
    drag.detached = p.y < strip.top() - m::TAB_DETACH_DISTANCE
        || p.y > strip.bottom() + m::TAB_DETACH_DISTANCE
        || !screen.contains(p);
    if !screen.contains(p) && !drag.left_window {
        drag.left_window = true;
        out.push(BarAction::LeftWindow);
    }
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    if escape {
        tabs.bar.drag = None;
        return;
    }
    if down {
        return;
    }
    let Some(drag) = tabs.bar.drag.take() else { return };
    if drag.detached {
        if drag.ids.len() >= tabs.tabs.len() {
            out.push(BarAction::MergeWindow(drag.pointer));
        } else {
            out.push(BarAction::Detach { ids: drag.ids, pointer: drag.pointer });
        }
        return;
    }
    drop_in_bar(tabs, &drag, strip);
}

/// Moves the dragged tabs to the gap under the ghost; a single tab joins or leaves groups by where it lands.
fn drop_in_bar(tabs: &mut Tabs, drag: &Drag, strip: Rect) {
    let units = std::mem::take(&mut tabs.bar.units);
    let k = insertion(&units, drag.probe(strip));
    let remaining = tabs.tabs.len() - drag.ids.len();
    let to = units.get(k).map_or(remaining, |u| u.first_tab);
    let group = if drag.group.is_some() { None } else { target_group(tabs, drag.ids[0], &units, k).map(str::to_owned) };
    tabs.bar.units = units;
    tabs.move_tabs(&drag.ids, to);
    if drag.group.is_none()
        && let Some(i) = tabs.position_of(drag.ids[0])
    {
        tabs.tabs[i].group = group;
    }
    tabs.normalize();
    if drag.group.is_none()
        && let Some(i) = tabs.position_of(drag.ids[0])
    {
        tabs.activate(i);
    }
}

/// Tab drags between windows (see `runner::tab_drag`).
impl Tabs {
    /// Tabs from another window hover at window x `x` (`count` tabs): the bar opens a gap there. `None` ends it.
    pub fn set_incoming(&mut self, hover: Option<(f32, usize)>) {
        self.bar.incoming = hover;
    }

    /// The system took the current drag over (it left the window).
    pub fn mark_native_drag(&mut self) {
        if let Some(d) = &mut self.bar.drag {
            d.native = true;
            d.detached = true;
        }
    }

    /// The number of tabs in a drag the system carries.
    pub fn native_drag(&self) -> Option<usize> {
        self.bar.drag.as_ref().filter(|d| d.native).map(|d| d.ids.len())
    }

    /// Pointer and number of tabs of a drag outside the bar that the app follows itself.
    pub fn detached_drag(&self) -> Option<(Pos2, usize)> {
        self.bar.drag.as_ref().filter(|d| d.detached && !d.native).map(|d| (d.pointer, d.ids.len()))
    }

    /// Ends the drag and returns its tabs.
    pub fn take_drag(&mut self) -> Option<Vec<u64>> {
        self.bar.drag.take().map(|d| d.ids)
    }

    /// Drops the dragged tabs back into this window's bar, centered at window x `x`.
    pub fn drop_drag_at(&mut self, x: f32) {
        let (Some(mut drag), Some(strip)) = (self.bar.drag.take(), self.bar.strip) else { return };
        drag.native = false;
        drag.detached = false;
        drag.pointer.x = x;
        drop_in_bar(self, &drag, strip);
    }
}

/// The group a single dragged tab `id` belongs to when dropped into gap `k`: dropped between members or right
/// behind an open group's chip it joins that group; between other tabs it leaves its group (the only tab of a
/// group takes the group along). So a group never holds a foreign tab, and a tab lands either inside a group as a
/// member or before / after it.
pub(super) fn target_group<'a>(tabs: &'a Tabs, id: u64, units: &[Unit], k: usize) -> Option<&'a str> {
    let own = tabs.position_of(id).and_then(|i| tabs.tabs[i].group.as_deref());
    let alone = own.is_some_and(|g| tabs.group_span(g).len() == 1);
    let left = k.checked_sub(1).and_then(|i| units.get(i));
    let right = units.get(k);
    let id_of = |g: Option<usize>| g.and_then(|g| tabs.groups.get(g)).map(|g| g.id.as_str());
    match (left, right) {
        (_, Some(r)) if !r.chip && r.group.is_some() => id_of(r.group),
        (Some(l), _) if l.chip && l.group.is_some() && !is_collapsed(tabs, l.group) => id_of(l.group),
        (Some(l), _) if !l.chip && l.group.is_some() && id_of(l.group) == own => own,
        _ if alone => own,
        _ => None,
    }
}

fn is_collapsed(tabs: &Tabs, group: Option<usize>) -> bool {
    group.and_then(|g| tabs.groups.get(g)).is_some_and(|g| g.collapsed)
}

/// Hovering a tab this long during a file drag shows it.
const SPRING_DELAY: f64 = 0.6;

/// A tab as a drop target for files: dropping goes into its folder; hovering it a moment shows it. Returns
/// whether a file drag is over the tab.
pub(super) fn file_drop_on_tab(
    tabs: &mut Tabs,
    ctx: &egui::Context,
    rect: Rect,
    i: usize,
    cmds: &mut Vec<super::menu::TabCmd>,
) -> bool {
    let id = tabs.tabs[i].id;
    if crate::drop::offer(ctx, rect, &tabs.tabs[i].path).is_none() {
        if tabs.bar.spring.is_some_and(|(t, _)| t == id) {
            tabs.bar.spring = None;
        }
        return false;
    }
    let now = ctx.input(|inp| inp.time);
    match tabs.bar.spring {
        Some((t, since)) if t == id => {
            if i != tabs.active && now - since >= SPRING_DELAY {
                cmds.push(super::menu::TabCmd::Activate(i));
            } else if i != tabs.active {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(SPRING_DELAY - (now - since)));
            }
        }
        _ => {
            tabs.bar.spring = Some((id, now));
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(SPRING_DELAY));
        }
    }
    true
}
