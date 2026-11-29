//! Mouse and keys of the timeline: a press on a segment selects its item (Ctrl toggles, Shift extends in the
//! skyline's order) and dragging it drags the selection out, a double click opens it (a folder shows its own
//! timeline); dragging across empty sky selects every item of the towers in the range, a click on an axis label
//! every item of its time range (gliding to its start where that lies out of view); the wheel (also with Ctrl)
//! zooms around the pointer, through the units at the ends of the pitch, Shift+wheel and sideways turns scroll
//! along the axis. The arrows along the axis go to the neighboring tower at the same height, the arrows across it
//! up and down a tower; Home / End and Page Up / Page Down go by towers. Other keys are the list's.

use super::super::core::ItemRef;
use super::super::geom::{V2, v2};
use super::super::{FileList, ListEvent};
use super::Hit;
use super::Timeline;
use crate::keys::Key;
use crate::list::view_cx::{ListRequest, ViewMut};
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
    pending_single: Option<ItemRef>,
    /// The view and the build of the towers the press was made on.
    view: u64,
    placed: u64,
    on_bar: bool,
}

#[derive(Default)]
pub(super) struct InputState {
    press: Option<Press>,
    /// The range being dragged along the axis (lane positions: start, end).
    pub(crate) range: Option<(f32, f32)>,
    /// Time of the last edge-scroll step.
    edge_tick: Option<f64>,
}

impl Timeline {
    /// Updates what is under the pointer and the hovered tower's glow (each paint).
    pub(super) fn hover(&mut self, over: bool, pointer: V2, cx: &gpui::App) {
        let dragging = self.input.press.is_some_and(|p| p.moved >= tm::DRAG_THRESHOLD);
        let hit = if over && !dragging { self.hit(pointer) } else { None };
        self.hover.set_hovered(hit);
        let tower = hit.and_then(Hit::segment).and_then(|pos| self.sky.tower_of(pos));
        let settings = &Shared::get(cx).settings();
        let glow = crate::anim::duration(tm::GLOW, settings);
        self.scenery.fx.hover(tower, crate::anim::now(), glow);
    }

    /// Scrolls along while a range is dragged to an edge; returns whether it did (another frame is needed).
    pub(super) fn drag_scroll(&mut self, vcx: &mut ViewMut<'_>) -> bool {
        if self.input.range.is_none() {
            self.input.edge_tick = None;
            return false;
        }
        let now = crate::anim::now();
        let dt = self.input.edge_tick.map_or(0.0, |t| (now - t) as f32).min(0.1);
        let f = self.frame;
        let along = f.along(vcx.core.pointer().pos);
        let dir = if along < f.start() + EDGE {
            -1.0
        } else if along > f.end() - EDGE {
            1.0
        } else {
            self.input.edge_tick = None;
            return false;
        };
        self.input.edge_tick = Some(now);
        let d = -dir * EDGE_SPEED * dt;
        vcx.core.viewport_mut().scroll_mut().by(if f.vertical { v2(0.0, d) } else { v2(d, 0.0) });
        self.update_range(vcx, vcx.core.pointer().pos);
        true
    }

    /// The dragged range follows the pointer; the selection becomes the range's start state plus every item of the
    /// towers the range reaches.
    fn update_range(&mut self, vcx: &mut ViewMut<'_>, p: V2) {
        let f = self.frame;
        // The offset may have moved since the last paint (edge scrolling).
        let zero = f.start() + self.lead() - self.offset(&vcx.read());
        let u = (f.along(p) - zero).clamp(0.0, self.sky.length());
        let Some(range) = self.input.range.as_mut() else { return };
        range.1 = u;
        let (a, b) = (range.0.min(range.1), range.0.max(range.1));
        let toggle = self.input.press.is_some_and(|pr| pr.command);
        let Some(order) = self.order(&vcx.read()) else { return };
        let towers = self.sky.visible(a, b);
        let items = towers.flat_map(|i| order.by_pos[self.sky.towers()[i].positions()].iter().copied());
        vcx.core.sel_mut().apply_band(items, toggle);
    }

    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, cx: &mut Context<FileList>) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        vcx.core.viewport_mut().set_keyboard_focus(false);
        vcx.request(ListRequest::EndTypeAhead);
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let current = self.current(&vcx.read());
        let on_bar = e.button == MouseButton::Left && vcx.core.viewport_mut().scroll_mut().press(p);
        if on_bar {
            self.stop_glide();
        }
        // The dots of a jump are empty sky to a press (they only have a tooltip).
        let hit = if current && !on_bar { self.hit(p) } else { None };
        let hit = hit.filter(|h| !matches!(h, Hit::Gap(_)));
        let mut press = Press {
            button: e.button,
            last: p,
            moved: 0.0,
            hit,
            command,
            pending_single: None,
            view: vcx.core.shown().version(),
            placed: self.towers.placed,
            on_bar,
        };
        let order = self.order(&vcx.read());
        let segment = hit.and_then(Hit::segment).zip(order).map(|(pos, o)| (pos, o.by_pos[pos]));
        match e.button {
            MouseButton::Left if on_bar => {}
            MouseButton::Left if e.click_count == 2 && !mods.shift && !command && !mods.alt => {
                if let Some((_, item)) = segment {
                    self.input.press = None;
                    vcx.core.sel_mut().select_only(item);
                    vcx.request(ListRequest::OpenSelected);
                    return cx.notify();
                }
            }
            MouseButton::Left => match segment {
                Some((pos, item)) => {
                    vcx.core.pointer_mut().drag_armed = true;
                    if mods.shift
                        && let Some(order) = order
                    {
                        vcx.core.sel_mut().select_range(&order.by_pos, pos, command);
                    } else if command {
                        vcx.core.sel_mut().toggle(item);
                    } else if vcx.core.sel().is_selected(item) {
                        press.pending_single = Some(vcx.core.content().item_ref(item));
                        vcx.core.sel_mut().set_cursor(Some(item));
                        vcx.core.sel_mut().set_anchor(Some(item));
                    } else {
                        vcx.core.sel_mut().select_only(item);
                    }
                    // The view does not chase an item the user just clicked.
                    self.follows_cursor(vcx.core);
                }
                None if hit.is_none() => vcx.core.sel_mut().begin_band(command),
                None => {}
            },
            MouseButton::Middle => {
                if let Some((_, item)) = segment
                    && vcx.core.listing().item(item).is_dir()
                {
                    cx.emit(ListEvent::OpenInNewTab(vcx.item_path(item)));
                }
                return;
            }
            _ => {}
        }
        self.input.press = Some(press);
        cx.notify();
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, cx: &mut Context<FileList>) {
        let (p, pressed) = (V2::from_point(e.position), e.pressed_button);
        vcx.core.pointer_mut().pos = p;
        self.alt(vcx, e.modifiers.alt, cx);
        if let Some(press) = self.input.press.as_mut() {
            if pressed == Some(press.button) {
                let d = p - press.last;
                press.last = p;
                press.moved += d.x.abs() + d.y.abs();
                let press = *press;
                if press.on_bar {
                    if vcx.core.viewport_mut().scroll_mut().drag_to(p) {
                        cx.notify();
                    }
                    return;
                }
                if press.button == MouseButton::Left && press.hit.is_none() && press.moved >= tm::DRAG_THRESHOLD {
                    if self.input.range.is_none() {
                        let f = self.frame;
                        let start = (f.along(p - d) - f.zero).clamp(0.0, self.sky.length());
                        self.input.range = Some((start, start));
                    }
                    self.update_range(vcx, p);
                    cx.notify();
                }
                return;
            }
            // The release happened elsewhere.
            self.end_press(vcx);
        }
        let hit = if over { self.hit(p) } else { None };
        if hit != self.hover.hovered() {
            cx.notify();
        }
    }

    fn end_press(&mut self, vcx: &mut ViewMut<'_>) {
        self.input.press = None;
        if self.input.range.take().is_some() {
            vcx.core.sel_mut().end_band();
        }
        vcx.core.viewport_mut().scroll_mut().release();
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, button: MouseButton, p: V2, cx: &mut Context<FileList>) {
        vcx.core.pointer_mut().drag_armed = false;
        let Some(press) = self.input.press.filter(|pr| pr.button == button) else { return };
        let ranged = self.input.range.is_some();
        self.end_press(vcx);
        if press.on_bar || ranged || press.view != vcx.core.shown().version() || press.placed != self.towers.placed {
            // Also when the towers were built anew while the button was held: what was pressed is not there.
            return cx.notify();
        }
        let click = press.moved < tm::DRAG_THRESHOLD;
        match button {
            MouseButton::Left if click => self.click(vcx, press, cx),
            MouseButton::Right if click => {
                match press.hit.and_then(Hit::segment) {
                    Some(pos) => {
                        let Some(item) = self.order(&vcx.read()).and_then(|o| o.by_pos.get(pos).copied()) else {
                            return cx.notify();
                        };
                        if vcx.core.sel().is_selected(item) {
                            vcx.core.sel_mut().set_cursor(Some(item));
                        } else {
                            vcx.core.sel_mut().select_only(item);
                        }
                    }
                    _ if !press.command => vcx.core.sel_mut().clear(),
                    _ => {}
                }
                self.follows_cursor(vcx.core);
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    /// A left click (pressed and released without moving).
    fn click(&mut self, vcx: &mut ViewMut<'_>, press: Press, cx: &gpui::App) {
        match press.hit {
            Some(Hit::Segment(_) | Hit::Cut { .. }) => {
                if let Some(item) = press.pending_single.and_then(|r| vcx.core.content().resolve(r)) {
                    vcx.core.sel_mut().select_only(item);
                }
            }
            Some(Hit::Label(from, to)) => {
                if !press.command {
                    vcx.core.sel_mut().clear();
                }
                let Some(order) = self.order(&vcx.read()) else { return };
                let range = self.sky.between(from, to);
                for pos in range.clone() {
                    vcx.core.sel_mut().set(order.by_pos[pos], true);
                }
                if !range.is_empty() {
                    let (first, last) = (order.by_pos[range.start], order.by_pos[range.end - 1]);
                    vcx.core.sel_mut().set_anchor(Some(first));
                    vcx.core.sel_mut().set_cursor(Some(last));
                    self.follows_cursor(vcx.core);
                    // A range starting out of view (the coarser label kept at the edge) comes into view.
                    if let Some(i) = self.sky.tower_of(range.start) {
                        self.show_tower(vcx, i, cx);
                    }
                }
            }
            None | Some(Hit::Gap(_)) if !press.command => vcx.core.sel_mut().clear(),
            None | Some(Hit::Gap(_)) => {}
        }
    }

    /// A key went down in the timeline; returns whether it was taken (moving through the towers and segments).
    pub(in crate::list) fn key_pressed(
        &mut self,
        vcx: &mut ViewMut<'_>,
        ks: &Keystroke,
        cx: &mut Context<FileList>,
    ) -> bool {
        let m = ks.modifiers;
        if m.alt {
            return false;
        }
        let vertical = self.frame.vertical;
        // Along the axis (towers) or across it (segments): -1 back, +1 on.
        let (along, across) = match (Key::of(ks), vertical) {
            (Some(Key::ArrowLeft), false) | (Some(Key::ArrowUp), true) => (-1, 0),
            (Some(Key::ArrowRight), false) | (Some(Key::ArrowDown), true) => (1, 0),
            (Some(Key::ArrowDown), false) | (Some(Key::ArrowLeft), true) => (0, -1),
            (Some(Key::ArrowUp), false) | (Some(Key::ArrowRight), true) => (0, 1),
            (Some(Key::PageUp), _) => (-(self.page() as i64), 0),
            (Some(Key::PageDown), _) => (self.page() as i64, 0),
            (Some(Key::Home), _) => (i64::MIN / 2, 0),
            (Some(Key::End), _) => (i64::MAX / 2, 0),
            _ => return false,
        };
        let sky = &self.sky;
        let n = sky.towers().len();
        let Some(order) = self.order(&vcx.read()).filter(|_| n > 0) else { return true };
        vcx.request(ListRequest::EndTypeAhead);
        let current = vcx.core.sel().cursor().and_then(|c| order.pos_of(c));
        let target = match current.and_then(|pos| Some((pos, sky.tower_of(pos)?))) {
            None => {
                if along < 0 {
                    sky.towers()[n - 1].first as usize
                } else {
                    0
                }
            }
            Some((pos, i)) if across != 0 => {
                let r = sky.towers()[i].positions();
                (pos as i64 + across).clamp(r.start as i64, r.end as i64 - 1) as usize
            }
            Some((pos, i)) => {
                let to = (i as i64 + along).clamp(0, n as i64 - 1) as usize;
                let level = pos - sky.towers()[i].first as usize;
                let t = sky.towers()[to];
                t.first as usize + level.min(t.count as usize - 1)
            }
        };
        let item = order.by_pos[target];
        let command = m.control || m.platform;
        if m.shift {
            vcx.core.sel_mut().select_range(&order.by_pos, target, command);
        } else if command {
            vcx.core.sel_mut().set_cursor(Some(item));
        } else {
            vcx.core.sel_mut().select_only(item);
        }
        vcx.core.viewport_mut().set_keyboard_focus(true);
        cx.notify();
        true
    }

    /// Towers in one view.
    fn page(&self) -> usize {
        let f = self.frame;
        ((f.length() / self.sky.pitch().max(1.0)) as usize).max(1)
    }
}

impl Timeline {
    /// The wheel over the view.
    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollWheelEvent, cx: &mut Context<FileList>) {
        let p = V2::from_point(e.position);
        let f = self.frame;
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
                self.zoom_at(vcx, tm::ZOOM_STEP.powf(notches), f.along(p), cx);
            }
            return;
        }
        // A notch moves one tower; touchpads keep their own distance.
        let d = e.delta.pixel_delta(gpui::px(self.sky.pitch().max(8.0) / LINES_PER_NOTCH * 3.0));
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        let along = if dx.abs() > dy.abs() { dx } else { dy };
        self.stop_glide();
        let delta = if f.vertical { v2(0.0, along) } else { v2(along, 0.0) };
        if vcx.core.viewport_mut().scroll_mut().by(delta) {
            cx.notify();
        }
    }
}

/// The window-level mouse listeners of a timeline frame.
pub(in crate::list) fn listen(this: WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let _ = list.update(cx, |l, cx| {
            if l.press_ends_rename(Some(V2::from_point(e.position)), window, cx) {
                l.with_views(cx, |v, vcx, cx| v.timeline.mouse_down(vcx, e, cx));
            }
        });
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
        let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.timeline.mouse_move(vcx, e, over, cx)));
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let p = V2::from_point(e.position);
            let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.timeline.mouse_up(vcx, e.button, p, cx)));
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let _ = this.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.timeline.wheel(vcx, e, cx)));
        cx.stop_propagation();
    });
}
