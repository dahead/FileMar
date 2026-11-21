//! Mouse of the timeline. A press on a card selects it (Ctrl toggles, Shift extends through time) and dragging it
//! drags the selection out; a press on a cluster selects all its files. A double click opens a file and zooms a
//! cluster or an axis label to fit. A click on "+N" shows the rest of its moment, a click on an axis label selects
//! its unit's items. Dragging the empty background pans (and coasts on when released moving), with Ctrl or Shift it
//! draws a selection band instead. The wheel scrolls along the axis, Ctrl+wheel zooms around the pointer. The
//! overview strip has its own handling ([`super::overview`]).

use super::super::geom::{Rect, V2};
use super::super::{FileList, ListEvent};
use super::{Hit, overview::Grab};
use crate::theme::timeline as tm;
use filemar_core::timeline::layout::BlockKind;
use gpui::{
    Context, DispatchPhase, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta,
    ScrollWheelEvent, WeakEntity, Window,
};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;

/// What a press does while the button is held.
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Bar,
    Overview(Grab),
    Pan,
    Band,
    Card,
}

/// A button held down on the timeline.
#[derive(Clone, Copy)]
struct Press {
    button: MouseButton,
    last: V2,
    /// Pointer travel since the press (pixels).
    moved: f32,
    hit: Option<Hit>,
    command: bool,
    shift: bool,
    action: Action,
    /// Pressed on an already selected item without modifiers: on release without dragging only it stays selected.
    pending_single: Option<u32>,
    /// The order and the placement the press was made on: its hit means something else once one changed.
    generation: u64,
    placed: u64,
    /// Pan speed along the offset (pixels per second) and the time of the last move.
    velocity: f32,
    time: f64,
}

#[derive(Default)]
pub(super) struct InputState {
    press: Option<Press>,
    /// Where the selection band started (layout coordinates: along, across).
    band: Option<(f32, f32)>,
    /// Time of the last edge-scroll step.
    edge_tick: Option<f64>,
}

impl InputState {
    /// No button is held beyond a click.
    pub fn idle(&self) -> bool {
        self.press.is_none_or(|p| p.moved < tm::DRAG_THRESHOLD)
    }

    pub fn pressed(&self) -> Option<Hit> {
        self.press.filter(|p| p.action == Action::Card).and_then(|p| p.hit)
    }
}

impl FileList {
    /// The selection band on screen.
    pub(super) fn timeline_band_rect(&self) -> Option<Rect> {
        let (a, c) = self.timeline.input.band?;
        let tl = &self.timeline;
        let start = tl.frame.rect((a, a), (c, c), tl.offset(&self.scroll), tl.layout.length).min;
        Some(Rect::from_two_pos(start, self.pointer.pos))
    }

    /// The selection becomes the band's start state plus every item whose card the band touches.
    fn timeline_update_band(&mut self) {
        let Some((a0, c0)) = self.timeline.input.band else { return };
        let tl = &self.timeline;
        let (f, off, len) = (tl.frame, tl.offset(&self.scroll), tl.layout.length);
        let (a1, c1) = (f.along_at(self.pointer.pos, off, len), f.across_at(self.pointer.pos));
        let (amin, amax, cmin, cmax) = (a0.min(a1), a0.max(a1), c0.min(c1), c0.max(c1));
        let lanes = tl.laid.map_or(1, |l| l.1.lanes);
        let touches = |(a, c): ((f32, f32), (f32, f32))| a.0 < amax && a.1 > amin && c.0 < cmax && c.1 > cmin;
        let mut items = Vec::new();
        for i in tl.layout.visible(amin, amax) {
            let b = tl.layout.blocks[i];
            match b.kind {
                BlockKind::Column { shown } => {
                    for lane in 0..shown {
                        if touches(tl.item_extent(b.x0, b.x1, lane)) {
                            items.push(tl.by_time[(b.first + lane) as usize]);
                        }
                    }
                    if b.hidden() > 0 && touches(tl.item_extent(b.x0, b.x1, shown)) {
                        items.extend_from_slice(&tl.by_time[(b.first + shown) as usize..b.positions().end]);
                    }
                }
                BlockKind::Cluster { .. } if touches(tl.cluster_extent(b.x0, b.x1, lanes)) => {
                    items.extend_from_slice(&tl.by_time[b.positions()]);
                }
                _ => {}
            }
        }
        let toggle = self.timeline.input.press.is_some_and(|p| p.command);
        self.sel.apply_band(items.into_iter(), toggle);
    }

    /// Scrolls along while a band is dragged to an edge; returns whether it did (another frame is needed).
    pub(super) fn timeline_drag_scroll(&mut self) -> bool {
        if self.timeline.input.band.is_none() {
            self.timeline.input.edge_tick = None;
            return false;
        }
        let now = crate::anim::now();
        let dt = self.timeline.input.edge_tick.map_or(0.0, |t| (now - t) as f32).min(0.1);
        let (p, f) = (self.pointer.pos, self.timeline.frame);
        let (at, lo, hi) =
            if f.vertical { (p.y, f.band.top(), f.band.bottom()) } else { (p.x, f.band.left(), f.band.right()) };
        let dir = if at < lo + tm::EDGE {
            -1.0
        } else if at > hi - tm::EDGE {
            1.0
        } else {
            self.timeline.input.edge_tick = None;
            return false;
        };
        self.timeline.input.edge_tick = Some(now);
        self.timeline_scroll_by(dir * tm::EDGE_SPEED * dt, false);
        self.timeline_update_band();
        true
    }

    /// Selects the items of `range` (positions) as a press on a cluster does.
    pub(super) fn timeline_select_range(&mut self, range: std::ops::Range<usize>, command: bool, shift: bool) {
        if range.is_empty() {
            return;
        }
        let tl = &self.timeline;
        let items = &tl.by_time[range.clone()];
        if shift {
            self.sel.select_range(&tl.by_time, range.end - 1, command);
            return;
        }
        let on = !(command && items.iter().all(|&i| self.sel.is_selected(i)));
        if !command {
            self.sel.clear();
        }
        for &i in items {
            self.sel.set(i, on);
        }
        (self.sel.anchor, self.sel.cursor) = (items.first().copied(), items.first().copied());
        self.timeline.followed = self.sel.cursor;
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
        let tl = &mut self.timeline;
        tl.scroll.stop();
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let current = tl.built.is_some_and(|k| k.0 == self.view_version);
        let grab = (e.button == MouseButton::Left).then(|| self.timeline_overview_press(p, cx)).flatten();
        let on_bar = grab.is_none() && e.button == MouseButton::Left && self.scroll.press(p);
        let hit = if current && !on_bar && grab.is_none() { self.timeline_hit(p) } else { None };
        let action = match (grab, hit) {
            (Some(g), _) => Action::Overview(g),
            _ if on_bar => Action::Bar,
            (_, Some(Hit::Item(_) | Hit::Cluster(_))) => Action::Card,
            (_, Some(_)) => Action::Pan,
            (_, None) if command || mods.shift => Action::Band,
            (_, None) => Action::Pan,
        };
        let mut press = Press {
            button: e.button,
            last: p,
            moved: 0.0,
            hit,
            command,
            shift: mods.shift,
            action,
            pending_single: None,
            generation: self.timeline.generation,
            placed: self.timeline.placed,
            velocity: 0.0,
            time: crate::anim::now(),
        };
        let plain = !mods.shift && !command && !mods.alt;
        match e.button {
            MouseButton::Left if matches!(action, Action::Bar | Action::Overview(_)) => {}
            MouseButton::Left if e.click_count == 2 && plain => match hit {
                Some(Hit::Item(pos)) => {
                    let item = self.timeline_item(pos);
                    self.sel.select_only(item);
                    self.open_selected(cx);
                    return cx.notify();
                }
                Some(Hit::Cluster(b)) => {
                    let b = self.timeline.layout.blocks[b];
                    return self.timeline_fit_range(b.t0, b.t1, cx);
                }
                Some(Hit::Label(from, to)) => {
                    let r = self.timeline.groups.between(from, to);
                    if !r.is_empty() {
                        let times = &self.timeline.groups.times;
                        let (a, z) = (times[r.start], times[r.end - 1]);
                        return self.timeline_fit_range(a, z, cx);
                    }
                }
                _ => {}
            },
            MouseButton::Left => match hit {
                Some(Hit::Item(pos)) => {
                    let item = self.timeline_item(pos);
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
                Some(Hit::Cluster(b)) => {
                    let range = self.timeline.layout.blocks[b].positions();
                    self.timeline_select_range(range, command, mods.shift);
                    self.pointer.drag_armed = true;
                }
                None if action == Action::Band => {
                    self.sel.begin_band(command);
                    let tl = &self.timeline;
                    let (off, len) = (tl.offset(&self.scroll), tl.layout.length);
                    self.timeline.input.band = Some((tl.frame.along_at(p, off, len), tl.frame.across_at(p)));
                }
                _ => {}
            },
            MouseButton::Middle => {
                if let Some(Hit::Item(pos)) = hit {
                    let item = self.timeline_item(pos);
                    if self.listing.item(item as usize).is_dir() {
                        cx.emit(ListEvent::OpenInNewTab(self.item_path(item as usize)));
                    }
                    return;
                }
                press.action = Action::Pan;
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
                let now = crate::anim::now();
                let along = if self.timeline.frame.vertical { d.y } else { d.x };
                let dt = ((now - press.time) as f32).max(1e-3);
                press.velocity = press.velocity * 0.6 + (-along / dt) * 0.4;
                press.time = now;
                let press = *press;
                match press.action {
                    Action::Bar => {
                        if self.scroll.drag_to(p) {
                            cx.notify();
                        }
                    }
                    Action::Overview(grab) => self.timeline_overview_drag(grab, p, cx),
                    Action::Pan if press.moved >= tm::DRAG_THRESHOLD => {
                        self.timeline_scroll_by(-along, false);
                        cx.notify();
                    }
                    Action::Band if press.moved >= tm::DRAG_THRESHOLD => {
                        self.timeline_update_band();
                        cx.notify();
                    }
                    _ => {}
                }
                return;
            }
            // The release happened elsewhere.
            self.timeline_end_press();
        }
        let hit = if over { self.timeline_hit(p) } else { None };
        if hit != self.timeline.hovered || self.timeline.frame.overview.is_some_and(|r| r.contains(p)) {
            cx.notify();
        }
    }

    fn timeline_end_press(&mut self) {
        self.timeline.input.press = None;
        if self.timeline.input.band.take().is_some() {
            self.sel.end_band();
        }
        self.scroll.release();
    }

    fn timeline_mouse_up(&mut self, button: MouseButton, p: V2, cx: &mut Context<Self>) {
        self.pointer.drag_armed = false;
        let Some(press) = self.timeline.input.press.filter(|pr| pr.button == button) else { return };
        self.timeline_end_press();
        let click = press.moved < tm::DRAG_THRESHOLD;
        if press.action == Action::Pan && !click {
            // Released while moving: the view coasts on.
            let still = crate::anim::now() - press.time > 0.08;
            self.timeline.scroll.fling(if still { 0.0 } else { press.velocity }, crate::anim::now());
            return cx.notify();
        }
        if !click || press.generation != self.timeline.generation || press.placed != self.timeline.placed {
            // Dragged, or the items or their places changed while the button was held.
            return cx.notify();
        }
        match button {
            MouseButton::Left => self.timeline_click(press, cx),
            MouseButton::Right => {
                match press.hit {
                    Some(Hit::Cluster(b)) => {
                        let range = self.timeline.layout.blocks[b].positions();
                        let items = &self.timeline.by_time[range];
                        if !items.iter().all(|&i| self.sel.is_selected(i)) {
                            self.sel.clear();
                            for &i in items {
                                self.sel.set(i, true);
                            }
                        }
                        self.sel.cursor = items.first().copied();
                    }
                    Some(Hit::Item(pos)) => {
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
            Some(Hit::Item(_)) => {
                if let Some(item) = press.pending_single {
                    self.sel.select_only(item);
                }
            }
            Some(Hit::More(b)) => {
                // The moment's other items get columns of their own.
                let first = self.timeline.layout.blocks[b].first;
                self.timeline.layout.unfolded.insert(first);
                self.timeline.laid = None;
            }
            Some(Hit::Label(from, to)) => {
                let range = self.timeline.groups.between(from, to);
                self.timeline_select_range(range, press.command, press.shift);
            }
            Some(Hit::Cluster(_)) => {}
            Some(Hit::Gap(_)) | None if !press.command && press.action != Action::Band => self.sel.clear(),
            _ => {}
        }
        cx.notify();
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
        if matches!(e.button, MouseButton::Left | MouseButton::Right | MouseButton::Middle) {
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
                l.timeline_zoom_at(tm::ZOOM_STEP.powf(f64::from(notches)), p, cx);
                return;
            }
            let pitch = l.timeline.laid.map_or(tm::ITEM_W, |x| x.1.pitch) * tm::NOTCH_COLUMNS;
            let d = e.delta.pixel_delta(gpui::px(pitch / LINES_PER_NOTCH));
            let (dx, dy) = (f32::from(d.x), f32::from(d.y));
            // Along the axis: the wheel's vertical turn too when the axis runs sideways.
            let along = if l.timeline.frame.vertical || dy.abs() >= dx.abs() { dy } else { dx };
            l.timeline_scroll_by(-along, matches!(e.delta, ScrollDelta::Lines(_)));
            cx.notify();
        });
        cx.stop_propagation();
    });
}
