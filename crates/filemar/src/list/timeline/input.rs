//! Mouse and keys of the timeline: a press on a segment selects its item (Ctrl toggles, Shift extends in the
//! skyline's order) and dragging it drags the selection out, a double click opens it (a folder shows its own
//! timeline); dragging across empty sky selects every item of the towers in the range, a click on an axis label
//! every item of its time range (gliding to its start where that lies out of view); the wheel (also with Ctrl)
//! zooms around the pointer, through the units at the ends of the pitch, Shift+wheel and sideways turns scroll
//! along the axis. The arrows along the axis go to the neighboring tower at the same height, the arrows across it
//! up and down a tower; Home / End and Page Up / Page Down go by towers. Other keys are the list's.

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
/// Touchpad travel (pixels) that zooms as much as one wheel notch.
const PIXELS_PER_NOTCH: f32 = 50.0;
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
    /// Ctrl (or Cmd) was held.
    command: bool,
    /// Pressed on an already selected item without modifiers: on release without dragging only it stays selected.
    pending_single: Option<u32>,
    /// The view and the build of the towers the press was made on.
    view: u64,
    placed: u64,
    on_bar: bool,
}

#[derive(Default)]
pub(super) struct InputState {
    press: Option<Press>,
    /// The range being dragged along the axis (lane positions: start, end).
    pub range: Option<(f32, f32)>,
    /// Time of the last edge-scroll step.
    edge_tick: Option<f64>,
}

impl FileList {
    /// Updates what is under the pointer and the hovered tower's glow (each paint).
    pub(super) fn timeline_hover(&mut self, over: bool, pointer: V2, cx: &gpui::App) {
        let dragging = self.views.timeline.input.press.is_some_and(|p| p.moved >= tm::DRAG_THRESHOLD);
        let hit = if over && !dragging { self.timeline_hit(pointer) } else { None };
        self.views.timeline.hovered = hit;
        let tower = hit.and_then(Hit::segment).and_then(|pos| self.views.timeline.sky.tower_of(pos));
        let settings = &Shared::get(cx).settings;
        let glow = crate::anim::duration(tm::GLOW, settings);
        self.views.timeline.fx.hover(tower, crate::anim::now(), glow);
    }

    /// Scrolls along while a range is dragged to an edge; returns whether it did (another frame is needed).
    pub(super) fn timeline_drag_scroll(&mut self) -> bool {
        if self.views.timeline.input.range.is_none() {
            self.views.timeline.input.edge_tick = None;
            return false;
        }
        let now = crate::anim::now();
        let dt = self.views.timeline.input.edge_tick.map_or(0.0, |t| (now - t) as f32).min(0.1);
        let f = self.views.timeline.frame;
        let along = f.along(self.core.pointer.pos);
        let dir = if along < f.start() + EDGE {
            -1.0
        } else if along > f.end() - EDGE {
            1.0
        } else {
            self.views.timeline.input.edge_tick = None;
            return false;
        };
        self.views.timeline.input.edge_tick = Some(now);
        let d = -dir * EDGE_SPEED * dt;
        self.core.scroll.by(if f.vertical { v2(0.0, d) } else { v2(d, 0.0) });
        self.timeline_update_range(self.core.pointer.pos);
        true
    }

    /// The dragged range follows the pointer; the selection becomes the range's start state plus every item of the
    /// towers the range reaches.
    fn timeline_update_range(&mut self, p: V2) {
        let f = self.views.timeline.frame;
        // The offset may have moved since the last paint (edge scrolling).
        let zero = f.start() + self.views.timeline.lead() - self.timeline_offset();
        let u = (f.along(p) - zero).clamp(0.0, self.views.timeline.sky.length());
        let Some(range) = self.views.timeline.input.range.as_mut() else { return };
        range.1 = u;
        let (a, b) = (range.0.min(range.1), range.0.max(range.1));
        let toggle = self.views.timeline.input.press.is_some_and(|pr| pr.command);
        let tl = &*self.views.timeline;
        let towers = tl.sky.visible(a, b);
        let items = towers.flat_map(|i| tl.by_pos[tl.sky.towers[i].positions()].iter().copied());
        self.core.sel.apply_band(items, toggle);
    }

    fn timeline_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.core.focus, cx);
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        if self.rename.is_some() {
            if self.rename_rect().is_some_and(|r| r.contains(p)) {
                return;
            }
            self.finish_rename(true, window, cx);
        }
        self.core.keyboard_focus = false;
        self.type_ahead.reset();
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let current = self.timeline_current();
        let on_bar = e.button == MouseButton::Left && self.core.scroll.press(p);
        if on_bar {
            self.timeline_stop_glide();
        }
        // The dots of a jump are empty sky to a press (they only have a tooltip).
        let hit = if current && !on_bar { self.timeline_hit(p) } else { None };
        let hit = hit.filter(|h| !matches!(h, Hit::Gap(_)));
        let mut press = Press {
            button: e.button,
            last: p,
            moved: 0.0,
            hit,
            command,
            pending_single: None,
            view: self.core.view_version,
            placed: self.views.timeline.placed,
            on_bar,
        };
        let segment = hit.and_then(Hit::segment).map(|pos| (pos, self.views.timeline.by_pos[pos]));
        match e.button {
            MouseButton::Left if on_bar => {}
            MouseButton::Left if e.click_count == 2 && !mods.shift && !command && !mods.alt => {
                if let Some((_, item)) = segment {
                    self.views.timeline.input.press = None;
                    self.core.sel.select_only(item);
                    self.open_selected(cx);
                    return cx.notify();
                }
            }
            MouseButton::Left => match segment {
                Some((pos, item)) => {
                    self.core.pointer.drag_armed = true;
                    if mods.shift {
                        self.core.sel.select_range(&self.views.timeline.by_pos, pos, command);
                    } else if command {
                        self.core.sel.toggle(item);
                    } else if self.core.sel.is_selected(item) {
                        press.pending_single = Some(item);
                        (self.core.sel.cursor, self.core.sel.anchor) = (Some(item), Some(item));
                    } else {
                        self.core.sel.select_only(item);
                    }
                    // The view does not chase an item the user just clicked.
                    self.views.timeline.followed = self.core.sel.cursor;
                }
                None if hit.is_none() => self.core.sel.begin_band(command),
                None => {}
            },
            MouseButton::Middle => {
                if let Some((_, item)) = segment
                    && self.core.listing.item(item as usize).is_dir()
                {
                    cx.emit(ListEvent::OpenInNewTab(self.item_path(item as usize)));
                }
                return;
            }
            _ => {}
        }
        self.views.timeline.input.press = Some(press);
        cx.notify();
    }

    fn timeline_mouse_move(&mut self, e: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) {
        let (p, pressed) = (V2::from_point(e.position), e.pressed_button);
        self.core.pointer.pos = p;
        self.timeline_alt(e.modifiers.alt, cx);
        if let Some(press) = self.views.timeline.input.press.as_mut() {
            if pressed == Some(press.button) {
                let d = p - press.last;
                press.last = p;
                press.moved += d.x.abs() + d.y.abs();
                let press = *press;
                if press.on_bar {
                    if self.core.scroll.drag_to(p) {
                        cx.notify();
                    }
                    return;
                }
                if press.button == MouseButton::Left && press.hit.is_none() && press.moved >= tm::DRAG_THRESHOLD {
                    if self.views.timeline.input.range.is_none() {
                        let f = self.views.timeline.frame;
                        let start = (f.along(p - d) - f.zero).clamp(0.0, self.views.timeline.sky.length());
                        self.views.timeline.input.range = Some((start, start));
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
        if hit != self.views.timeline.hovered {
            cx.notify();
        }
    }

    fn timeline_end_press(&mut self) {
        self.views.timeline.input.press = None;
        if self.views.timeline.input.range.take().is_some() {
            self.core.sel.end_band();
        }
        self.core.scroll.release();
    }

    fn timeline_mouse_up(&mut self, button: MouseButton, p: V2, cx: &mut Context<Self>) {
        self.core.pointer.drag_armed = false;
        let Some(press) = self.views.timeline.input.press.filter(|pr| pr.button == button) else { return };
        let ranged = self.views.timeline.input.range.is_some();
        self.timeline_end_press();
        if press.on_bar || ranged || press.view != self.core.view_version || press.placed != self.views.timeline.placed
        {
            // Also when the towers were built anew while the button was held: what was pressed is not there.
            return cx.notify();
        }
        let click = press.moved < tm::DRAG_THRESHOLD;
        match button {
            MouseButton::Left if click => self.timeline_click(press, cx),
            MouseButton::Right if click => {
                match press.hit.and_then(Hit::segment) {
                    Some(pos) => {
                        let item = self.views.timeline.by_pos[pos];
                        if self.core.sel.is_selected(item) {
                            self.core.sel.cursor = Some(item);
                        } else {
                            self.core.sel.select_only(item);
                        }
                    }
                    _ if !press.command => self.core.sel.clear(),
                    _ => {}
                }
                self.views.timeline.followed = self.core.sel.cursor;
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    /// A left click (pressed and released without moving).
    fn timeline_click(&mut self, press: Press, cx: &gpui::App) {
        match press.hit {
            Some(Hit::Segment(_) | Hit::Cut { .. }) => {
                if let Some(item) = press.pending_single {
                    self.core.sel.select_only(item);
                }
            }
            Some(Hit::Label(from, to)) => {
                if !press.command {
                    self.core.sel.clear();
                }
                let range = self.views.timeline.sky.between(from, to);
                for pos in range.clone() {
                    self.core.sel.set(self.views.timeline.by_pos[pos], true);
                }
                if !range.is_empty() {
                    let (first, last) =
                        (self.views.timeline.by_pos[range.start], self.views.timeline.by_pos[range.end - 1]);
                    (self.core.sel.anchor, self.core.sel.cursor) = (Some(first), Some(last));
                    self.views.timeline.followed = self.core.sel.cursor;
                    // A range starting out of view (the coarser label kept at the edge) comes into view.
                    if let Some(i) = self.views.timeline.sky.tower_of(range.start) {
                        self.timeline_show_tower(i, cx);
                    }
                }
            }
            None | Some(Hit::Gap(_)) if !press.command => self.core.sel.clear(),
            None | Some(Hit::Gap(_)) => {}
        }
    }

    /// A key went down in the timeline; returns whether it was taken (moving through the towers and segments).
    pub(in crate::list) fn timeline_key_down(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        if m.alt {
            return false;
        }
        let vertical = self.views.timeline.frame.vertical;
        // Along the axis (towers) or across it (segments): -1 back, +1 on.
        let (along, across) = match (ks.key.as_str(), vertical) {
            ("left", false) | ("up", true) => (-1, 0),
            ("right", false) | ("down", true) => (1, 0),
            ("down", false) | ("left", true) => (0, -1),
            ("up", false) | ("right", true) => (0, 1),
            ("pageup", _) => (-(self.timeline_page() as i64), 0),
            ("pagedown", _) => (self.timeline_page() as i64, 0),
            ("home", _) => (i64::MIN / 2, 0),
            ("end", _) => (i64::MAX / 2, 0),
            _ => return false,
        };
        let sky = &self.views.timeline.sky;
        let n = sky.towers.len();
        if n == 0 || !self.timeline_current() {
            return true;
        }
        self.type_ahead.reset();
        let current = self.core.sel.cursor.and_then(|c| self.timeline_pos_of(c));
        let target = match current.and_then(|pos| Some((pos, sky.tower_of(pos)?))) {
            None => {
                if along < 0 {
                    sky.towers[n - 1].first as usize
                } else {
                    0
                }
            }
            Some((pos, i)) if across != 0 => {
                let r = sky.towers[i].positions();
                (pos as i64 + across).clamp(r.start as i64, r.end as i64 - 1) as usize
            }
            Some((pos, i)) => {
                let to = (i as i64 + along).clamp(0, n as i64 - 1) as usize;
                let level = pos - sky.towers[i].first as usize;
                let t = sky.towers[to];
                t.first as usize + level.min(t.count as usize - 1)
            }
        };
        let item = self.views.timeline.by_pos[target];
        let command = m.control || m.platform;
        if m.shift {
            self.core.sel.select_range(&self.views.timeline.by_pos, target, command);
        } else if command {
            self.core.sel.cursor = Some(item);
        } else {
            self.core.sel.select_only(item);
        }
        self.core.keyboard_focus = true;
        cx.notify();
        true
    }

    /// Towers in one view.
    fn timeline_page(&self) -> usize {
        let f = self.views.timeline.frame;
        ((f.length() / self.views.timeline.sky.pitch().max(1.0)) as usize).max(1)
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
        let _ = list.update(cx, |l, cx| l.timeline_mouse_move(e, over, cx));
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
            let f = l.views.timeline.frame;
            let (wx, wy) = match e.delta {
                ScrollDelta::Lines(d) => (d.x, d.y),
                ScrollDelta::Pixels(d) => (f32::from(d.x), f32::from(d.y)),
            };
            // The wheel zooms like a map; Shift+wheel and sideways turns (tilt wheel, touchpad) scroll along.
            let command = e.modifiers.control || e.modifiers.platform;
            if command || (!e.modifiers.shift && wy.abs() >= wx.abs()) {
                let notches = match e.delta {
                    ScrollDelta::Lines(_) => wy / LINES_PER_NOTCH,
                    ScrollDelta::Pixels(_) => wy / PIXELS_PER_NOTCH,
                };
                if notches != 0.0 {
                    l.timeline_zoom_at(tm::ZOOM_STEP.powf(notches), f.along(p), cx);
                }
                return;
            }
            // A notch moves one tower; touchpads keep their own distance.
            let d = e.delta.pixel_delta(gpui::px(l.views.timeline.sky.pitch().max(8.0) / LINES_PER_NOTCH * 3.0));
            let (dx, dy) = (f32::from(d.x), f32::from(d.y));
            let along = if dx.abs() > dy.abs() { dx } else { dy };
            l.timeline_stop_glide();
            let delta = if f.vertical { v2(0.0, along) } else { v2(along, 0.0) };
            if l.core.scroll.by(delta) {
                cx.notify();
            }
        });
        cx.stop_propagation();
    });
}
