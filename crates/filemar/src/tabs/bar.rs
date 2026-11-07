//! The tab bar in the title bar: layout with animated positions and widths (keyed by tab id, so tabs slide instead
//! of jumping), interaction (activate on press, middle click and close button close, drag to reorder or detach,
//! context menus) and the new-tab button. After closing a tab with the pointer, the tabs keep their width until the
//! pointer leaves the bar, so the next close button lands under the pointer (`filemar-ui` §3).

use super::Tabs;
use super::drag::{self, Drag, Unit};
use super::list_menu;
use super::menu::{self, TabCmd};
use super::paint::{self, CloseLook, TabLook};
use crate::anim::Anim;
use crate::icons::Icons;
use crate::theme::{Palette, metrics as m};
use egui::{PointerButton, Pos2, Rect, Sense, Ui, pos2, vec2};
use filemar_core::settings::Settings;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// What the tab bar asks of its window.
pub enum BarAction {
    /// The last tab was closed.
    CloseWindow,
    /// A new tab was opened with Ctrl+T or "+": the address bar takes the focus.
    FocusAddress,
    /// Tabs moving to a new window; groups all of whose tabs move go along (see `Tabs::take_bundle`).
    MoveToNewWindow { ids: Vec<u64> },
    /// Tabs (a group) moving to the window with this session id.
    MoveToWindow { ids: Vec<u64>, window: String },
    /// Closing these tabs needs the user's confirmation first.
    ConfirmClose(Vec<u64>),
    /// Tabs dragged out of the bar and released at `pointer` (window coordinates).
    Detach { ids: Vec<u64>, pointer: Pos2 },
    /// Ask for a group's name and color (`new`: it was just created).
    NameGroup { group: String, new: bool },
    /// Folder color of a tab's folder (the tab shows it).
    FolderColor { path: std::path::PathBuf, color: Option<filemar_core::folder_colors::Rgb> },
    /// Every tab was dragged out: the window joins the one under the pointer.
    MergeWindow(Pos2),
    /// A tab drag left the window (the system may take it over).
    LeftWindow,
}

pub struct BarEnv<'a> {
    pub icons: &'a mut Icons,
    pub palette: &'static Palette,
    pub settings: &'a Settings,
    pub reduced_motion: bool,
    /// Animate at [`m::LOW_FRAME_RATE_INTERVAL`] (software rendering without a GPU).
    pub low_frame_rate: bool,
    /// The open windows (a group can move to another one).
    pub windows: menu::Windows<'a>,
}

#[derive(Clone, Copy)]
enum Kind {
    /// Group index.
    Chip(usize),
    /// Tab index.
    Tab(usize),
}

#[derive(Clone, Copy)]
struct Item {
    kind: Kind,
    key: u64,
    unit: usize,
    x: f32,
    w: f32,
}

struct Slot {
    x: Anim,
    w: Anim,
    frame: u64,
}

#[derive(Default)]
pub struct BarState {
    slots: HashMap<u64, Slot>,
    items: Vec<Item>,
    pub(super) units: Vec<Unit>,
    chip_widths: Vec<f32>,
    frozen_width: Option<f32>,
    pub(super) drag: Option<Drag>,
    initialized: bool,
    frame: u64,
    tab_width: f32,
    /// Tabs that do not fit are scrolled by this much (points).
    pub(super) scroll: f32,
    /// The tab the bar last scrolled into view (it follows the active tab only when that changes).
    scrolled_to: Option<u64>,
    /// Open the "List all tabs" menu in the next frame (command).
    pub(super) open_list: bool,
    /// Tab under a file drag and since when (it is shown after a moment, "spring-loaded").
    pub(super) spring: Option<(u64, f64)>,
    /// Tabs from another window hovering at this x, and how many (a gap opens there).
    pub(super) incoming: Option<(f32, usize)>,
    /// The tab strip of the last frame.
    pub(super) strip: Option<Rect>,
}

impl BarState {
    /// Opens the "List all tabs" menu.
    pub fn open_list(&mut self) {
        self.open_list = true;
    }
}

impl BarState {
    /// Index of the gap at window x `x` (dropping tabs from another window), in tab indices.
    pub fn tab_index_at(&self, tabs_len: usize, x: f32) -> usize {
        self.units.iter().find(|u| x < (u.x0 + u.x1) / 2.0).map_or(tabs_len, |u| u.first_tab)
    }
}

fn chip_key(group_id: &str) -> u64 {
    let mut h = DefaultHasher::new();
    group_id.hash(&mut h);
    h.finish() | 1 << 63
}

/// Shows the tab bar in `strip`; window-level results go to `out`.
pub fn show(tabs: &mut Tabs, ui: &mut Ui, strip: Rect, env: &mut BarEnv, out: &mut Vec<BarAction>) {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let dur = if env.reduced_motion { 0.0 } else { m::MOTION_MOVE };
    let mut cmds: Vec<TabCmd> = Vec::new();
    // "List all tabs" at the right end; the tabs and "+" use the rest.
    let list = Rect::from_min_max(pos2(strip.right() - m::NEW_TAB_BUTTON, strip.top()), strip.max);
    list_menu::button(ui, list, tabs, env.palette, &mut cmds);
    let strip = Rect::from_min_max(strip.min, pos2(list.left() - 4.0, strip.bottom()));
    tabs.bar.strip = Some(strip);
    let hovered = ctx.pointer_hover_pos().is_some_and(|p| strip.contains(p));
    if hovered && tabs.bar.drag.is_none() {
        // The wheel scrolls tabs that do not fit.
        let delta = ctx.input(|i| i.smooth_scroll_delta);
        tabs.bar.scroll -= delta.x + delta.y;
    }
    drag::update(tabs, &ctx, strip, out);
    layout(tabs, ui, strip, now, dur);
    let clip = Rect::from_min_max(strip.min, pos2(strip.right() - m::NEW_TAB_BUTTON - 4.0, strip.bottom()));
    let mut sui = ui.new_child(egui::UiBuilder::new().max_rect(strip));
    sui.set_clip_rect(clip.intersect(ui.clip_rect()));
    let sui = &mut sui;

    let items = std::mem::take(&mut tabs.bar.items);
    let pressed = ctx.input(|i| i.pointer.primary_pressed());
    let dragging = tabs.bar.drag.is_some();
    let tab_top = strip.top() + m::TAB_TOP_GAP;
    for (n, item) in items.iter().enumerate() {
        if item.w < 1.0 {
            continue;
        }
        let rect = Rect::from_min_max(pos2(item.x, tab_top), pos2(item.x + item.w, strip.bottom()));
        match item.kind {
            Kind::Chip(g) => chip(tabs, sui, rect, g, dragging, env.windows, &mut cmds),
            Kind::Tab(i) => {
                let id = sui.scope_id().with(("tab", tabs.tabs[i].id));
                let resp = sui.interact(rect, id, Sense::click_and_drag());
                let active = i == tabs.active;
                let file_drop = drag::file_drop_on_tab(tabs, &ctx, rect, i, &mut cmds);
                let hovered = (resp.hovered() && !dragging) || file_drop;
                let pinned = tabs.tabs[i].pinned;
                let show_close =
                    !pinned && !dragging && (active || hovered) && (active || item.w >= m::TAB_CLOSE_MIN_WIDTH);
                let close = show_close.then(|| {
                    let r = paint::close_rect(rect);
                    let c = sui.interact(r, id.with("close"), Sense::click());
                    (r, c)
                });
                let next_plain = items.get(n + 1).is_some_and(|x| matches!(x.kind, Kind::Tab(j) if j != tabs.active));
                let look = TabLook {
                    active,
                    hovered,
                    close: close.as_ref().map(|(r, c)| CloseLook {
                        rect: *r,
                        hovered: c.hovered(),
                        pressed: c.is_pointer_button_down_on(),
                    }),
                    group: tabs.tabs[i].group.as_deref().and_then(|g| tabs.group(g)).map(|g| menu::rgb(g.color)),
                    separator: !active && !hovered && next_plain,
                    opacity: 1.0,
                };
                paint::tab(sui, rect, &tabs.tabs[i], &look, env.icons, env.palette, env.settings);
                let close_hovered = close.as_ref().is_some_and(|(_, c)| c.hovered());
                if close.as_ref().is_some_and(|(_, c)| c.clicked()) || resp.clicked_by(PointerButton::Middle) {
                    tabs.bar.frozen_width = Some(tabs.bar.tab_width);
                    cmds.push(TabCmd::Close(i));
                } else if pressed && hovered && !close_hovered {
                    cmds.push(TabCmd::Activate(i));
                }
                if resp.drag_started_by(PointerButton::Primary) {
                    let origin = ctx.input(|inp| inp.pointer.press_origin()).unwrap_or(rect.min);
                    let width = if pinned { m::TAB_PINNED_WIDTH } else { tabs.bar.tab_width };
                    let ids = vec![tabs.tabs[i].id];
                    tabs.bar.drag = Some(Drag {
                        ids,
                        group: None,
                        grab: origin - rect.min,
                        pointer: origin,
                        detached: false,
                        width,
                        left_window: false,
                        native: false,
                    });
                }
                resp.context_menu(|ui| menu::tab_menu(ui, tabs, i, env.windows, &mut cmds));
                if !dragging {
                    super::hover::card(resp, &tabs.tabs[i], tabs, env.palette);
                }
            }
        }
    }
    group_lines(tabs, sui, &items, strip);
    paint_ghost(tabs, ui, strip, env);
    let end = items.iter().map(|i| i.x + i.w).fold(strip.left(), f32::max);
    let x = (end + 4.0).min(strip.right() - m::NEW_TAB_BUTTON);
    let button = Rect::from_center_size(
        pos2(x + m::NEW_TAB_BUTTON / 2.0, (tab_top + strip.bottom()) / 2.0),
        vec2(m::NEW_TAB_BUTTON, m::NEW_TAB_BUTTON),
    );
    if paint::new_tab_button(ui, button, env.palette) {
        cmds.push(TabCmd::NewTab);
    }
    tabs.bar.items = items;

    if ctx.pointer_hover_pos().is_none_or(|p| !strip.contains(p)) {
        tabs.bar.frozen_width = None;
    }
    for cmd in cmds {
        menu::apply(tabs, cmd, out);
    }
    let moving = tabs.bar.slots.values().any(|s| s.x.is_moving(now, dur) || s.w.is_moving(now, dur));
    if tabs.bar.drag.is_some() {
        ctx.request_repaint();
    } else if moving && env.low_frame_rate {
        // Time-based animation: fewer frames only make it coarser, never slower.
        ctx.request_repaint_after(m::LOW_FRAME_RATE_INTERVAL);
    } else if moving {
        ctx.request_repaint();
    }
}

fn chip(
    tabs: &mut Tabs,
    ui: &mut Ui,
    rect: Rect,
    g: usize,
    dragging: bool,
    windows: menu::Windows,
    cmds: &mut Vec<TabCmd>,
) {
    let group = &tabs.groups[g];
    let gid = group.id.clone();
    let resp = ui.interact(rect, ui.scope_id().with(("chip", &gid)), Sense::click_and_drag());
    let count = tabs.group_span(&gid).len();
    paint::chip(ui, rect, group, count, resp.hovered() && !dragging, 1.0);
    if resp.clicked() {
        cmds.push(TabCmd::ToggleGroup(gid.clone()));
    }
    if resp.drag_started_by(PointerButton::Primary) {
        let origin = ui.ctx().input(|i| i.pointer.press_origin()).unwrap_or(rect.min);
        let collapsed = tabs.groups[g].collapsed;
        let width = rect.width() + if collapsed { 0.0 } else { count as f32 * tabs.bar.tab_width };
        let ids = tabs.group_tab_ids(&gid);
        tabs.bar.drag = Some(Drag {
            ids,
            group: Some(gid.clone()),
            grab: origin - rect.min,
            pointer: origin,
            detached: false,
            width,
            left_window: false,
            native: false,
        });
    }
    resp.context_menu(|ui| menu::group_menu(ui, tabs, &gid, windows, cmds));
    if !dragging {
        let name = menu::group_label(&tabs.groups[g].name);
        let tip = if count == 1 {
            filemar_core::tf!("{} – 1 tab", name)
        } else {
            filemar_core::tf!("{} – {} tabs", name, count)
        };
        resp.on_hover_text(tip);
    }
}

/// Computes the target position of every chip and tab (with a gap where dragged tabs would land) and animates
/// towards it.
fn layout(tabs: &mut Tabs, ui: &Ui, strip: Rect, now: f64, dur: f32) {
    let mut items = std::mem::take(&mut tabs.bar.items);
    let mut units = std::mem::take(&mut tabs.bar.units);
    let mut chip_widths = std::mem::take(&mut tabs.bar.chip_widths);
    items.clear();
    units.clear();
    chip_widths.clear();
    for group in &tabs.groups {
        chip_widths.push(paint::chip_width(ui, group, tabs.group_span(&group.id).len()));
    }
    let collapsed = |i: usize| tabs.tabs[i].group.as_deref().and_then(|g| tabs.group(g)).is_some_and(|g| g.collapsed);
    let pinned = tabs.pinned_count();
    let visible = (pinned..tabs.tabs.len()).filter(|&i| !collapsed(i)).count().max(1);
    let chips: f32 = chip_widths.iter().sum();
    let avail = strip.width() - chips - m::NEW_TAB_BUTTON - 8.0 - pinned as f32 * m::TAB_PINNED_WIDTH;
    let natural = (avail / visible as f32).clamp(m::TAB_MIN_WIDTH, m::TAB_MAX_WIDTH);
    let tab_w = tabs.bar.frozen_width.filter(|f| f * visible as f32 <= avail).unwrap_or(natural);
    tabs.bar.tab_width = tab_w;

    let drag = tabs.bar.drag.as_ref();
    let dragged = |id: u64| drag.is_some_and(|d| d.ids.contains(&id));
    let group_drag = drag.is_some_and(|d| d.group.is_some());
    let mut x = strip.left();
    let mut rest = 0usize;
    let mut prev_group: Option<&str> = None;
    for (i, tab) in tabs.tabs.iter().enumerate() {
        if dragged(tab.id) {
            continue;
        }
        let gi = tab.group.as_deref().and_then(|g| tabs.groups.iter().position(|x| x.id == g));
        let starts_group = tab.group.is_some() && tab.group.as_deref() != prev_group;
        prev_group = tab.group.as_deref();
        let is_collapsed = gi.is_some_and(|g| tabs.groups[g].collapsed);
        if let (true, Some(g)) = (starts_group, gi) {
            let w = chip_widths[g];
            units.push(Unit { first_tab: rest, group: Some(g), chip: true, x0: x, x1: x + w });
            items.push(Item { kind: Kind::Chip(g), key: chip_key(&tabs.groups[g].id), unit: units.len() - 1, x, w });
            x += w;
        }
        let w = if is_collapsed {
            0.0
        } else if tab.pinned {
            m::TAB_PINNED_WIDTH
        } else {
            tab_w
        };
        let joins_chip_unit = gi.is_some() && (is_collapsed || group_drag);
        if joins_chip_unit {
            if let Some(u) = units.last_mut() {
                u.x1 = x + w;
            }
        } else {
            units.push(Unit { first_tab: rest, group: gi, chip: false, x0: x, x1: x + w });
        }
        items.push(Item { kind: Kind::Tab(i), key: tab.id, unit: units.len() - 1, x, w });
        x += w;
        rest += 1;
    }
    let active = tabs.tabs[tabs.active].id;
    let view = ScrollView { scroll: &mut tabs.bar.scroll, scrolled_to: &mut tabs.bar.scrolled_to, active };
    scroll_into_view(view, &mut items, &mut units, strip);
    // The gap for dragged tabs.
    if let Some(d) = drag.filter(|d| !d.detached) {
        let k = drag::insertion(&units, d.probe(strip));
        for item in &mut items {
            if item.unit >= k {
                item.x += d.width;
            }
        }
    }
    // The gap for tabs from another window hovering here.
    if let Some((x, count)) = tabs.bar.incoming {
        let k = drag::insertion(&units, x);
        let w = tab_w * count.clamp(1, 3) as f32;
        for item in &mut items {
            if item.unit >= k {
                item.x += w;
            }
        }
    }
    tabs.bar.frame += 1;
    let frame = tabs.bar.frame;
    let first = !tabs.bar.initialized;
    tabs.bar.initialized = true;
    for item in &mut items {
        let slot = tabs.bar.slots.entry(item.key).or_insert_with(|| Slot {
            x: Anim::new(item.x),
            w: Anim::new(if first { item.w } else { 0.0 }),
            frame,
        });
        slot.frame = frame;
        slot.x.set(item.x, now, dur);
        slot.w.set(item.w, now, dur);
        item.x = slot.x.get(now, dur);
        item.w = slot.w.get(now, dur);
    }
    let keep: Vec<u64> = drag.map(|d| d.ids.clone()).unwrap_or_default();
    tabs.bar.slots.retain(|key, s| s.frame == frame || keep.contains(key));
    tabs.bar.items = items;
    tabs.bar.units = units;
    tabs.bar.chip_widths = chip_widths;
}

/// Scrolls tabs that do not fit, so that a newly activated tab is visible; shifts items and units by the scroll.
struct ScrollView<'a> {
    scroll: &'a mut f32,
    scrolled_to: &'a mut Option<u64>,
    active: u64,
}

fn scroll_into_view(view: ScrollView, items: &mut [Item], units: &mut [Unit], strip: Rect) {
    let right = strip.right() - m::NEW_TAB_BUTTON - 8.0;
    let end = items.iter().map(|i| i.x + i.w).fold(strip.left(), f32::max);
    let mut scroll = view.scroll.clamp(0.0, (end - right).max(0.0));
    let active = view.active;
    if *view.scrolled_to != Some(active) {
        *view.scrolled_to = Some(active);
        if let Some(a) = items.iter().find(|i| i.key == active) {
            if a.x - scroll < strip.left() {
                scroll = a.x - strip.left();
            } else if a.x + a.w - scroll > right {
                scroll = (a.x + a.w - right).max(0.0);
            }
        }
    }
    *view.scroll = scroll;
    for item in items {
        item.x -= scroll;
    }
    for unit in units {
        unit.x0 -= scroll;
        unit.x1 -= scroll;
    }
}

/// The colored line under each group's chip and members.
fn group_lines(tabs: &Tabs, ui: &Ui, items: &[Item], strip: Rect) {
    let mut i = 0;
    while i < items.len() {
        let Kind::Chip(g) = items[i].kind else {
            i += 1;
            continue;
        };
        let x0 = items[i].x;
        let mut x1 = items[i].x + items[i].w - m::GROUP_CHIP_MARGIN;
        i += 1;
        while i < items.len()
            && matches!(items[i].kind, Kind::Tab(t) if tabs.tabs[t].group.as_deref() == Some(tabs.groups[g].id.as_str()))
        {
            x1 = x1.max(items[i].x + items[i].w);
            i += 1;
        }
        paint::group_line(ui, x0, x1, strip.bottom(), menu::rgb(tabs.groups[g].color));
    }
}

/// The dragged tabs: in the bar at the pointer, or – detached – floating under the pointer.
fn paint_ghost(tabs: &mut Tabs, ui: &Ui, strip: Rect, env: &mut BarEnv) {
    let Some(drag) = tabs.bar.drag.as_ref().filter(|d| !d.native) else { return };
    let top = strip.top() + m::TAB_TOP_GAP;
    let (mut x, y, opacity) = if drag.detached {
        (drag.pointer.x - drag.grab.x, drag.pointer.y - drag.grab.y, 0.75)
    } else {
        (drag.ghost_x(strip), top, 1.0)
    };
    let tab_w = tabs.bar.tab_width;
    let height = strip.bottom() - top;
    let ghost_left = x;
    // A single tab in the bar shows the group it would land in, so joining or leaving a group is visible before
    // the drop; group members and detached tabs keep their own group.
    let target = (drag.group.is_none() && !drag.detached).then(|| {
        let k = drag::insertion(&tabs.bar.units, drag.probe(strip));
        let g = drag::target_group(tabs, drag.ids[0], &tabs.bar.units, k);
        g.and_then(|g| tabs.group(g)).map(|g| menu::rgb(g.color))
    });
    if let Some(gid) = &drag.group
        && let Some(g) = tabs.groups.iter().position(|x| &x.id == gid)
    {
        let w = tabs.bar.chip_widths.get(g).copied().unwrap_or(m::GROUP_CHIP_DOT);
        let count = drag.ids.len();
        paint::chip(ui, Rect::from_min_size(pos2(x, y), vec2(w, height)), &tabs.groups[g], count, true, opacity);
        if let Some(slot) = tabs.bar.slots.get_mut(&chip_key(gid)) {
            slot.x.snap(x);
        }
        x += w;
        if tabs.groups[g].collapsed {
            return;
        }
    }
    for id in drag.ids.clone() {
        let Some(i) = tabs.position_of(id) else { continue };
        let tab_w = if tabs.tabs[i].pinned { m::TAB_PINNED_WIDTH } else { tab_w };
        let rect = Rect::from_min_size(pos2(x, y), vec2(tab_w, height));
        let own = || tabs.tabs[i].group.as_deref().and_then(|g| tabs.group(g)).map(|g| menu::rgb(g.color));
        let group = target.unwrap_or_else(own);
        let active = i == tabs.active;
        let look = TabLook { active, hovered: false, close: None, group, separator: false, opacity };
        paint::tab(ui, rect, &tabs.tabs[i], &look, env.icons, env.palette, env.settings);
        if let Some(color) = group {
            paint::group_line(ui, ghost_left, x + tab_w, rect.bottom(), color.gamma_multiply(opacity));
        }
        if let Some(slot) = tabs.bar.slots.get_mut(&id) {
            slot.x.snap(x);
            slot.w.snap(tab_w);
        }
        x += tab_w;
    }
}
