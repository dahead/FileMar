//! Mouse and keys of the landscape: a press on an item selects it (Ctrl toggles, Shift extends) and dragging it
//! drags the selection out, a double click opens it; an item found in the subfolders is picked instead (Ctrl or
//! Shift adds), and Esc lets the picked items go; dragging anywhere else turns the view; holding the right
//! button turns the view and lets W/A/S/D (Q/E down and up, Shift faster) walk, a right click without moving opens
//! the context menu; the wheel moves forward and back; Home flies to the overview. A click on a line chooses its
//! road, Esc or a click on empty ground lets it go. In the FSN view a plain click also flies to what it selected, a
//! click on a wire rides along it and the arrow keys step through the tree (`super::fsn`); its overview map takes
//! the presses on it (`super::map`). Other keys are the
//! list's.

use super::super::geom::V2;
use super::super::{FileList, ListEvent};
use crate::theme::scape as sm;
use filemar_core::scape::camera::Camera;
use filemar_core::scape::math::{Vec3, vec3};
use filemar_core::scape::scene::Owner;
use gpui::{
    Context, DispatchPhase, Hitbox, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta,
    ScrollWheelEvent, WeakEntity, Window,
};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;

/// Walking keys held down (bits: forward, back, left, right, down, up).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct KeysHeld(u8);

impl KeysHeld {
    fn bit(key: &str) -> Option<u8> {
        let bit = match key {
            k if k.eq_ignore_ascii_case("w") => 0,
            k if k.eq_ignore_ascii_case("s") => 1,
            k if k.eq_ignore_ascii_case("a") => 2,
            k if k.eq_ignore_ascii_case("d") => 3,
            k if k.eq_ignore_ascii_case("q") => 4,
            k if k.eq_ignore_ascii_case("e") => 5,
            _ => return None,
        };
        Some(1 << bit)
    }

    fn axis(self, pos: u8, neg: u8) -> f32 {
        f32::from(self.0 >> pos & 1) - f32::from(self.0 >> neg & 1)
    }
}

/// A button held down on the landscape.
#[derive(Clone, Copy)]
struct Press {
    button: MouseButton,
    last: V2,
    /// Pointer travel since the press (pixels).
    moved: f32,
    owner: Option<Owner>,
    /// Ctrl (or Cmd) was held, Shift was held.
    command: bool,
    shift: bool,
    /// Pressed on an already selected item without modifiers: on release without dragging only it stays selected.
    pending_single: Option<u32>,
    /// The scene the press was made on: its rows are positions in that view, of no use once it changed.
    scene: super::SceneKey,
}

#[derive(Default)]
pub(super) struct InputState {
    keys: KeysHeld,
    press: Option<Press>,
}

impl InputState {
    /// The walking direction (not normalized) from the keys held, only while the right button is down.
    pub fn walk_direction(&self, camera: &Camera) -> Vec3 {
        if !self.press.is_some_and(|p| p.button == MouseButton::Right) || self.keys == KeysHeld::default() {
            return Vec3::ZERO;
        }
        let k = self.keys;
        camera.flat_forward() * k.axis(0, 1) + camera.right() * k.axis(3, 2) + vec3(0.0, k.axis(5, 4), 0.0)
    }
}

impl FileList {
    /// A key went down in the landscape; returns whether it was taken (walking keys while the right button is held,
    /// Home, Esc while a road is chosen).
    pub(in crate::list) fn scape_key_down(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        let plain = !(m.control || m.platform || m.alt || m.shift);
        if ks.key == "home" && plain {
            self.scape_overview(cx);
            return true;
        }
        if self.is_fsn() && plain && self.fsn_key(&ks.key, cx) {
            return true;
        }
        if ks.key == "escape" && plain && self.views.scape.roads.chosen.is_some() {
            self.scape_choose_road(None, cx);
            return true;
        }
        if ks.key == "escape" && plain && !self.views.scape.picked.is_empty() {
            self.views.scape.picked.clear();
            cx.notify();
            return true;
        }
        let walking = self.views.scape.input.press.is_some_and(|p| p.button == MouseButton::Right);
        match KeysHeld::bit(&ks.key) {
            Some(bit) if walking && !(m.control || m.platform || m.alt) => {
                self.views.scape.input.keys.0 |= bit;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    pub(in crate::list) fn scape_key_up(&mut self, ks: &Keystroke) {
        if let Some(bit) = KeysHeld::bit(&ks.key) {
            self.views.scape.input.keys.0 &= !bit;
        }
    }

    fn scape_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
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
        if self.scape_map_down(e.button, p) {
            return cx.notify();
        }
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        // The scene is rebuilt on paint: a row of a scene older than the view would name another item (or none).
        let scene = self.scape_key();
        let current = self.views.scape.built == Some(scene);
        let owner = self.scape_pick(p).filter(|_| current).map(|b| self.views.scape.scene.blocks[b as usize].owner);
        let (shift, pending_single) = (mods.shift, None);
        let mut press = Press { button: e.button, last: p, moved: 0.0, owner, command, shift, pending_single, scene };
        match e.button {
            MouseButton::Left if e.click_count == 2 && !mods.shift && !command && !mods.alt => {
                self.views.scape.input.press = None;
                match owner {
                    Some(Owner::Row(row)) => {
                        self.core.sel.select_only(self.core.view[row as usize]);
                        self.open_selected(cx);
                    }
                    Some(Owner::Node(node)) => {
                        self.scape_pick_node(node, false);
                        self.scape_open_picked(false, cx);
                    }
                    Some(Owner::Behind(i)) => self.scape_open_behind(i, cx),
                    _ => {}
                }
                return cx.notify();
            }
            MouseButton::Left => {
                if let Some(Owner::Node(node)) = owner {
                    self.scape_pick_node(node, command || mods.shift);
                } else if let Some(Owner::Row(row)) = owner {
                    self.views.scape.picked.clear();
                    let item = self.core.view[row as usize];
                    self.core.pointer.drag_armed = true;
                    if mods.shift {
                        self.core.sel.select_range(&self.core.view, row as usize, command);
                    } else if command {
                        self.core.sel.toggle(item);
                    } else if self.core.sel.is_selected(item) {
                        press.pending_single = Some(item);
                        (self.core.sel.cursor, self.core.sel.anchor) = (Some(item), Some(item));
                    } else {
                        self.core.sel.select_only(item);
                    }
                    // The camera does not chase an item the user just clicked.
                    self.views.scape.followed = self.core.sel.cursor;
                }
            }
            MouseButton::Middle => {
                match owner {
                    Some(Owner::Row(row)) => {
                        let item = self.core.view[row as usize] as usize;
                        if self.core.listing.item(item).is_dir() {
                            cx.emit(ListEvent::OpenInNewTab(self.item_path(item)));
                        }
                    }
                    Some(Owner::Behind(i)) => self.scape_behind_new_tab(i, cx),
                    _ => {}
                }
                return;
            }
            _ => {}
        }
        self.views.scape.input.press = Some(press);
        cx.notify();
    }

    fn scape_mouse_move(&mut self, p: V2, pressed: Option<MouseButton>, over: bool, cx: &mut Context<Self>) {
        self.core.pointer.pos = p;
        if self.scape_map_move(p, pressed, cx) {
            return;
        }
        let over = over && !self.scape_in_map(p);
        let s = &mut *self.views.scape;
        if let Some(press) = s.input.press.as_mut() {
            if pressed == Some(press.button) {
                let d = p - press.last;
                press.last = p;
                press.moved += d.x.abs() + d.y.abs();
                // A press on an item drags the items (GPUI's drag); everywhere else it turns the view.
                let dragging_items = press.button == MouseButton::Left && matches!(press.owner, Some(Owner::Row(_)));
                if press.moved >= sm::DRAG_THRESHOLD && !dragging_items {
                    s.user_moved();
                    s.camera.turn(d.x * sm::LOOK_PER_PIXEL, -d.y * sm::LOOK_PER_PIXEL);
                    cx.notify();
                }
                return;
            }
            // The release happened elsewhere.
            s.input.press = None;
            s.input.keys = KeysHeld::default();
        }
        let hovered = if over { self.scape_pick(p) } else { None };
        let (road, way) = self.scape_hover_lines(p, over && hovered.is_none());
        let roads = &self.views.scape.roads;
        if (hovered, road, way) != (self.views.scape.hovered, roads.hovered, roads.way) {
            (self.views.scape.hovered, self.views.scape.roads.hovered, self.views.scape.roads.way) =
                (hovered, road, way);
            cx.notify();
        }
    }

    /// The road (landscape) or the wire (FSN view) under the window point `p` when `free` (a line lies on the
    /// ground: any block under the pointer stands in front of it).
    pub(super) fn scape_hover_lines(&self, p: V2, free: bool) -> (Option<u32>, Option<(u32, usize)>) {
        match free {
            false => (None, None),
            true if self.is_fsn() => (None, self.scape_pick_way(p)),
            true => (self.scape_pick_road(p), None),
        }
    }

    fn scape_mouse_up(&mut self, button: MouseButton, p: V2, cx: &mut Context<Self>) {
        self.core.pointer.drag_armed = false;
        if self.scape_map_up(button, p, cx) {
            self.views.scape.input.press = None;
            return;
        }
        let Some(press) = self.views.scape.input.press.filter(|pr| pr.button == button) else { return };
        self.views.scape.input.press = None;
        if press.scene != self.scape_key() {
            // The items changed while the button was held: what was pressed is not where it was, so the release
            // selects nothing and opens no menu.
            self.views.scape.input.keys = KeysHeld::default();
            return cx.notify();
        }
        let click = press.moved < sm::DRAG_THRESHOLD;
        let plain = !(press.command || press.shift);
        match button {
            MouseButton::Left if click && plain && self.is_fsn() => {
                self.fsn_click(press.owner, press.pending_single, p, cx)
            }
            MouseButton::Left if click => match press.owner {
                Some(Owner::Row(_)) => {
                    if let Some(item) = press.pending_single {
                        self.core.sel.select_only(item);
                    }
                }
                None if !press.command => {
                    let road = if self.is_fsn() { None } else { self.scape_pick_road(p) };
                    if road.is_none() {
                        self.core.sel.clear();
                        self.views.scape.picked.clear();
                    }
                    if road.is_some() || self.views.scape.roads.chosen.is_some() {
                        self.scape_choose_road(road, cx);
                    }
                }
                Some(Owner::Root | Owner::Behind(_)) if !press.command => {
                    self.core.sel.clear();
                    self.views.scape.picked.clear();
                }
                _ => {}
            },
            MouseButton::Right => {
                self.views.scape.input.keys = KeysHeld::default();
                if click {
                    match press.owner {
                        Some(Owner::Node(node)) => {
                            if !self.views.scape.picked.contains(&node) {
                                self.scape_pick_node(node, false);
                            }
                        }
                        Some(Owner::Row(row)) => {
                            self.views.scape.picked.clear();
                            let item = self.core.view[row as usize];
                            if self.core.sel.is_selected(item) {
                                self.core.sel.cursor = Some(item);
                            } else {
                                self.core.sel.select_only(item);
                            }
                            self.views.scape.followed = self.core.sel.cursor;
                        }
                        _ if !press.command => {
                            self.core.sel.clear();
                            self.views.scape.picked.clear();
                        }
                        _ => {}
                    }
                    cx.emit(ListEvent::ContextMenu(p.to_point()));
                }
            }
            _ => {}
        }
        cx.notify();
    }
}

impl FileList {
    /// A plain click in the FSN view, released on `owner`'s block (pressed on the already selected item
    /// `pending_single`): selects it and flies it to the middle of the view; on a wire, rides along it; on empty
    /// ground, lets the selection go.
    fn fsn_click(&mut self, owner: Option<Owner>, pending_single: Option<u32>, p: V2, cx: &mut Context<Self>) {
        if let Some(item) = pending_single {
            self.core.sel.select_only(item);
        }
        match owner.and_then(|o| self.views.scape.scene.block_of(o)) {
            Some(b) => self.fsn_go_to(b, cx),
            None => match self.scape_pick_way(p) {
                Some((road, member)) => self.fsn_travel(road, member, cx),
                None => {
                    self.core.sel.clear();
                    self.views.scape.picked.clear();
                }
            },
        }
    }
}

/// The window-level mouse listeners of a landscape frame.
pub(in crate::list) fn listen(this: WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let _ = list.update(cx, |l, cx| l.scape_mouse_down(e, window, cx));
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
        let _ = list.update(cx, |l, cx| l.scape_mouse_move(p, e.pressed_button, over, cx));
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let p = V2::from_point(e.position);
            let _ = list.update(cx, |l, cx| l.scape_mouse_up(e.button, p, cx));
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let notches = match e.delta {
            ScrollDelta::Lines(l) => l.y / LINES_PER_NOTCH,
            ScrollDelta::Pixels(p) => f32::from(p.y) / 50.0,
        };
        let _ = this.update(cx, |l, cx| l.scape_dolly(notches, cx));
        cx.stop_propagation();
    });
}
