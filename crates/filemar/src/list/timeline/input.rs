//! Mouse and keys of the timeline: a press on a card selects it (Ctrl toggles, Shift extends in time order) and
//! dragging it drags the selection out, a double click opens it; a click on a stack zooms into it (Ctrl or Shift
//! select its items instead), hovering fans it out and its fanned cards act like cards; dragging across the lane
//! selects every item in the range, a click on an axis label every item of its unit; the switch changes the unit;
//! the wheel scrolls along the lane, Ctrl+wheel zooms around the pointer. Left / Right, Home / End and Page Up /
//! Page Down move through the items in time order. Other keys are the list's.

use super::super::geom::{V2, v2};
use super::super::{FileList, ListEvent};
use super::Hit;
use crate::shared::Shared;
use crate::theme::timeline as tm;
use gpui::{
    Context, DispatchPhase, Hitbox, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta,
    ScrollWheelEvent, WeakEntity, Window,
};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;
/// Edge scrolling while a range is dragged: the edge's width and the speed (pixels per second).
const EDGE: f32 = 24.0;
const EDGE_SPEED: f32 = 900.0;

/// A button held down on the timeline.
#[derive(Clone, Copy)]
struct Press {
    button: MouseButton,
    last: V2,
    /// Pointer travel since the press (pixels).
    moved: f32,
    hit: Option<Hit>,
    /// Ctrl (or Cmd) and Shift were held.
    command: bool,
    shift: bool,
    /// Pressed on an already selected item without modifiers: on release without dragging only it stays selected.
    pending_single: Option<u32>,
    /// The view and the placement of the entries the press was made on: its entries mean other items once one of
    /// them changed.
    view: u64,
    placed: u64,
    /// The press is on the scroll bar.
    on_bar: bool,
}

#[derive(Default)]
pub(super) struct InputState {
    press: Option<Press>,
    /// The range being dragged across the lane (lane positions: start, end).
    pub range: Option<(f32, f32)>,
    /// Time of the last edge-scroll step.
    edge_tick: Option<f64>,
}

impl InputState {
    pub fn pressed_entry(&self) -> Option<usize> {
        match self.press?.hit? {
            Hit::Entry(e) => Some(e),
            _ => None,
        }
    }

    pub fn pressed_fanned(&self) -> Option<usize> {
        match self.press?.hit? {
            Hit::Fanned(pos) => Some(pos),
            _ => None,
        }
    }
}

impl FileList {
    /// The item at position `pos` of the time order.
    fn timeline_item(&self, pos: usize) -> u32 {
        self.timeline.by_time[pos]
    }

    /// The single item a hit names (a card or a fanned card), with its position in the time order.
    fn timeline_single(&self, hit: Option<Hit>) -> Option<(usize, u32)> {
        let pos = match hit? {
            Hit::Fanned(pos) => pos,
            Hit::Entry(e) if !self.timeline.lane.entries[e].is_stack() => self.timeline.lane.entries[e].first as usize,
            _ => return None,
        };
        Some((pos, self.timeline_item(pos)))
    }

    /// Updates what is under the pointer and which stack is fanned out (each paint).
    pub(super) fn timeline_hover(&mut self, over: bool, pointer: V2, cx: &gpui::App) {
        let dragging = self.timeline.input.press.is_some_and(|p| p.moved >= tm::DRAG_THRESHOLD);
        let hit = if over && !dragging { self.timeline_hit(pointer) } else { None };
        self.timeline.hovered = hit;
        let tl = &self.timeline;
        let keep = tl.fan.entry.is_some() && over && tl.fan.region.contains(pointer);
        let stack = |e: usize| tl.lane.entries.get(e).is_some_and(|en| en.is_stack());
        let want = if keep {
            tl.fan.entry
        } else {
            match hit {
                Some(Hit::Entry(e)) if stack(e) => Some(e),
                // The keyboard's item in a stack: its fan shows where it is.
                _ if self.keyboard_focus => {
                    self.sel.cursor.and_then(|c| self.timeline_entry_of(c)).filter(|&e| stack(e))
                }
                _ => None,
            }
        };
        if want != self.timeline.fan.entry {
            let duration = crate::anim::duration(tm::FAN_DURATION, &Shared::get(cx).settings);
            let fan = &mut self.timeline.fan;
            fan.entry = want;
            fan.open.snap(0.0);
            if want.is_some() {
                fan.open.set(1.0, crate::anim::now(), duration);
            } else {
                fan.cards.clear();
            }
        }
    }

    /// Scrolls along while a range is dragged to an edge; returns whether it did (another frame is needed).
    pub(super) fn timeline_drag_scroll(&mut self) -> bool {
        if self.timeline.input.range.is_none() {
            self.timeline.input.edge_tick = None;
            return false;
        }
        let now = crate::anim::now();
        let dt = self.timeline.input.edge_tick.map_or(0.0, |t| (now - t) as f32).min(0.1);
        let (p, area) = (self.pointer.pos, self.timeline.area);
        let dir = if p.x < area.left() + EDGE {
            -1.0
        } else if p.x > area.right() - EDGE {
            1.0
        } else {
            self.timeline.input.edge_tick = None;
            return false;
        };
        self.timeline.input.edge_tick = Some(now);
        self.scroll.by(v2(-dir * EDGE_SPEED * dt, 0.0));
        self.timeline_update_range(p);
        true
    }

    /// The dragged range follows the pointer; the selection becomes the range's start state plus every item of the
    /// cards the range reaches.
    fn timeline_update_range(&mut self, p: V2) {
        let offset = self.scroll.offset.x;
        let x = self.timeline.lane_x(p.x, offset).clamp(0.0, self.timeline.lane.width());
        let Some(range) = self.timeline.input.range.as_mut() else { return };
        range.1 = x;
        let (a, b) = (range.0.min(range.1), range.0.max(range.1));
        let toggle = self.timeline.input.press.is_some_and(|pr| pr.command);
        let tl = &self.timeline;
        let entries = tl.lane.visible(a, b);
        let items = entries.flat_map(|e| tl.by_time[tl.lane.entries[e].positions()].iter().copied());
        self.sel.apply_band(items, toggle);
    }

    fn timeline_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let p = V2::from_point(e.position);
        self.pointer.pos = p;
        if self.rename.is_some() {
            if self.rename_rect().is_some_and(|r| r.contains(p)) {
                return;
            }
            self.finish_rename(true, window, cx);
        }
        self.keyboard_focus = false;
        self.type_ahead.reset();
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let current = self.timeline.built.is_some_and(|k| k.0 == self.view_version);
        let on_bar = e.button == MouseButton::Left && self.scroll.press(p);
        let hit = if current && !on_bar { self.timeline_hit(p) } else { None };
        let mut press = Press {
            button: e.button,
            last: p,
            moved: 0.0,
            hit,
            command,
            shift: mods.shift,
            pending_single: None,
            view: self.view_version,
            placed: self.timeline.placed,
            on_bar,
        };
        match e.button {
            MouseButton::Left if on_bar => {}
            MouseButton::Left if e.click_count == 2 && !mods.shift && !command && !mods.alt => {
                if let Some((_, item)) = self.timeline_single(hit) {
                    self.timeline.input.press = None;
                    self.sel.select_only(item);
                    self.open_selected(cx);
                    return cx.notify();
                }
            }
            MouseButton::Left => match hit {
                Some(Hit::Entry(en)) if self.timeline.lane.entries[en].is_stack() => {
                    // Dragging a stack drags its items once they are all selected.
                    let entry = self.timeline.lane.entries[en];
                    let tl = &self.timeline;
                    self.pointer.drag_armed = tl.by_time[entry.positions()].iter().all(|&i| self.sel.is_selected(i));
                }
                Some(Hit::Entry(_) | Hit::Fanned(_)) => {
                    let Some((pos, item)) = self.timeline_single(hit) else { return };
                    self.pointer.drag_armed = true;
                    if mods.shift {
                        self.sel.select_range(&self.timeline.by_time, pos, command);
                    } else if command {
                        self.sel.toggle(item);
                    } else if self.sel.is_selected(item) {
                        press.pending_single = Some(item);
                        (self.sel.cursor, self.sel.anchor) = (Some(item), Some(item));
                    } else {
                        self.sel.select_only(item);
                    }
                    // The view does not chase an item the user just clicked.
                    self.timeline.followed = self.sel.cursor;
                }
                Some(Hit::Label(..) | Hit::Switch(_)) => {}
                None => {
                    self.sel.begin_band(command);
                }
            },
            MouseButton::Middle => {
                if let Some((_, item)) = self.timeline_single(hit)
                    && self.listing.item(item as usize).is_dir()
                {
                    cx.emit(ListEvent::OpenInNewTab(self.item_path(item as usize)));
                }
                return;
            }
            _ => {}
        }
        self.timeline.input.press = Some(press);
        cx.notify();
    }

    fn timeline_mouse_move(&mut self, p: V2, pressed: Option<MouseButton>, over: bool, cx: &mut Context<Self>) {
        self.pointer.pos = p;
        if let Some(press) = self.timeline.input.press.as_mut() {
            if pressed == Some(press.button) {
                let d = p - press.last;
                press.last = p;
                press.moved += d.x.abs() + d.y.abs();
                let press = *press;
                if press.on_bar {
                    if self.scroll.drag_to(p) {
                        cx.notify();
                    }
                    return;
                }
                if press.button == MouseButton::Left && press.hit.is_none() && press.moved >= tm::DRAG_THRESHOLD {
                    if self.timeline.input.range.is_none() {
                        let start = self.timeline.lane_x(p.x - d.x, self.scroll.offset.x);
                        self.timeline.input.range = Some((start, start));
                    }
                    self.timeline_update_range(p);
                    cx.notify();
                }
                return;
            }
            // The release happened elsewhere.
            self.timeline_end_press();
        }
        let hit = if over { self.timeline_hit(p) } else { None };
        let fan_left = self.timeline.fan.entry.is_some() && !self.timeline.fan.region.contains(p);
        if hit != self.timeline.hovered || fan_left {
            cx.notify();
        }
    }

    fn timeline_end_press(&mut self) {
        self.timeline.input.press = None;
        if self.timeline.input.range.take().is_some() {
            self.sel.end_band();
        }
        self.scroll.release();
    }

    fn timeline_mouse_up(&mut self, button: MouseButton, p: V2, cx: &mut Context<Self>) {
        self.pointer.drag_armed = false;
        let Some(press) = self.timeline.input.press.filter(|pr| pr.button == button) else { return };
        let ranged = self.timeline.input.range.is_some();
        self.timeline_end_press();
        if press.on_bar || ranged {
            return cx.notify();
        }
        if press.view != self.view_version || press.placed != self.timeline.placed {
            // The items or their places changed while the button was held: what was pressed is not where it was.
            return cx.notify();
        }
        let click = press.moved < tm::DRAG_THRESHOLD;
        match button {
            MouseButton::Left if click => self.timeline_click(press, cx),
            MouseButton::Right if click => {
                match press.hit {
                    Some(Hit::Entry(e)) => {
                        let entry = self.timeline.lane.entries[e];
                        let items = &self.timeline.by_time[entry.positions()];
                        if !items.iter().all(|&i| self.sel.is_selected(i)) {
                            self.sel.clear();
                            for &i in items {
                                self.sel.set(i, true);
                            }
                        }
                        self.sel.cursor = items.last().copied();
                    }
                    Some(Hit::Fanned(pos)) => {
                        let item = self.timeline_item(pos);
                        if self.sel.is_selected(item) {
                            self.sel.cursor = Some(item);
                        } else {
                            self.sel.select_only(item);
                        }
                    }
                    _ if !press.command => self.sel.clear(),
                    _ => {}
                }
                self.timeline.followed = self.sel.cursor;
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    /// A left click (pressed and released without moving).
    fn timeline_click(&mut self, press: Press, cx: &mut Context<Self>) {
        match press.hit {
            Some(Hit::Entry(e)) if self.timeline.lane.entries[e].is_stack() => {
                let entry = self.timeline.lane.entries[e];
                if press.command || press.shift {
                    let items = &self.timeline.by_time[entry.positions()];
                    let on = !(press.command && items.iter().all(|&i| self.sel.is_selected(i)));
                    if !press.command {
                        self.sel.clear();
                    }
                    for &i in items {
                        self.sel.set(i, on);
                    }
                } else {
                    self.timeline_open_stack(e, cx);
                }
            }
            Some(Hit::Entry(_) | Hit::Fanned(_)) => {
                if let Some(item) = press.pending_single {
                    self.sel.select_only(item);
                }
            }
            Some(Hit::Label(from, to)) => {
                if !press.command {
                    self.sel.clear();
                }
                let tl = &self.timeline;
                for pos in tl.lane.between(from, to) {
                    self.sel.set(tl.by_time[pos], true);
                }
                let range = self.timeline.lane.between(from, to);
                if !range.is_empty() {
                    let (first, last) = (self.timeline.by_time[range.start], self.timeline.by_time[range.end - 1]);
                    (self.sel.anchor, self.sel.cursor) = (Some(first), Some(last));
                    self.timeline.followed = self.sel.cursor;
                }
            }
            Some(Hit::Switch(unit)) => self.set_timeline_unit(unit, cx),
            None if !press.command => self.sel.clear(),
            None => {}
        }
    }

    /// A key went down in the timeline; returns whether it was taken (moving through the items in time order).
    pub(in crate::list) fn timeline_key_down(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        if m.alt {
            return false;
        }
        let n = self.timeline.by_time.len();
        let key = ks.key.as_str();
        if !matches!(key, "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown") {
            return false;
        }
        if n == 0 || matches!(key, "up" | "down") {
            return true;
        }
        self.type_ahead.reset();
        let page = ((self.timeline.area.width() / self.timeline.pitch()) as usize).max(1);
        let current = self.sel.cursor.and_then(|c| super::super::selection::row_of(&self.view, c));
        let target = match current.map(|row| self.timeline.lane.position[row] as usize) {
            None => match key {
                "end" | "left" | "pageup" => n - 1,
                _ => 0,
            },
            Some(pos) => match key {
                "left" => pos.saturating_sub(1),
                "right" => (pos + 1).min(n - 1),
                "pageup" => pos.saturating_sub(page),
                "pagedown" => (pos + page).min(n - 1),
                "home" => 0,
                _ => n - 1,
            },
        };
        let item = self.timeline_item(target);
        let command = m.control || m.platform;
        if m.shift {
            self.sel.select_range(&self.timeline.by_time, target, command);
        } else if command {
            self.sel.cursor = Some(item);
        } else {
            self.sel.select_only(item);
        }
        self.keyboard_focus = true;
        cx.notify();
        true
    }
}

/// The window-level mouse listeners of a timeline frame.
pub(in crate::list) fn listen(this: WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let _ = list.update(cx, |l, cx| l.timeline_mouse_down(e, window, cx));
        if matches!(e.button, MouseButton::Left | MouseButton::Right) {
            window.capture_pointer(hb.id);
        }
    });
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let over = hb.is_hovered(window);
        let p = V2::from_point(e.position);
        let _ = list.update(cx, |l, cx| l.timeline_mouse_move(p, e.pressed_button, over, cx));
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let p = V2::from_point(e.position);
            let _ = list.update(cx, |l, cx| l.timeline_mouse_up(e.button, p, cx));
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let p = V2::from_point(e.position);
        let _ = this.update(cx, |l, cx| {
            if e.modifiers.control || e.modifiers.platform {
                let notches = match e.delta {
                    ScrollDelta::Lines(l) => l.y / LINES_PER_NOTCH,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / 50.0,
                };
                l.timeline_zoom_at(tm::ZOOM_STEP.powf(f64::from(notches)), p.x, cx);
                return;
            }
            // A notch moves one card; touchpads keep their own distance. The lane runs sideways, so the wheel's
            // vertical turn scrolls along it too.
            let d = e.delta.pixel_delta(gpui::px(l.timeline.pitch() / LINES_PER_NOTCH));
            let (dx, dy) = (f32::from(d.x), f32::from(d.y));
            let along = if dx.abs() > dy.abs() { dx } else { dy };
            if l.scroll.by(v2(along, 0.0)) {
                cx.notify();
            }
        });
        cx.stop_propagation();
    });
}
