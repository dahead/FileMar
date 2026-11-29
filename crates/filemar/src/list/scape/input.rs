//! Mouse and keys of the landscape: a press on an item selects it (Ctrl toggles, Shift extends) and dragging it
//! drags the selection out, a double click opens it; an item found in the subfolders is picked instead (Ctrl or
//! Shift adds), and Esc lets the picked items go; dragging anywhere else turns the view; holding the right
//! button turns the view and lets W/A/S/D (Q/E down and up, Shift faster) walk, a right click without moving opens
//! the context menu; the wheel moves forward and back; Home flies to the overview. A click on a line chooses its
//! road, Esc or a click on empty ground lets it go. In the FSN view a plain click also flies to what it selected, a
//! click on a wire rides along it and the arrow keys step through the tree (`super::fsn`); its overview map takes
//! the presses on it (`super::map`). Other keys are the
//! list's.

use super::super::core::ItemRef;
use super::super::geom::V2;
use super::super::{FileList, ListEvent};
use super::Scape;
use crate::keys::Key;
use crate::list::view_cx::{ListRequest, ViewMut, ViewRead};
use crate::theme::scape as sm;
use filemar_core::settings::ViewMode;
use filemar_scenes::scape::Camera;
use filemar_scenes::scape::Owner;
use filemar_scenes::scape::{Vec3, vec3};
use gpui::{
    Context, DispatchPhase, Hitbox, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta,
    ScrollWheelEvent, WeakEntity, Window,
};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;

/// Walking keys held down (bits: forward, back, left, right, down, up).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct KeysHeld(u8);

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
pub(super) struct Press {
    button: MouseButton,
    last: V2,
    /// Pointer travel since the press (pixels).
    moved: f32,
    owner: Option<Owner>,
    /// Ctrl (or Cmd) was held, Shift was held.
    command: bool,
    shift: bool,
    /// Pressed on an already selected item without modifiers: on release without dragging only it stays selected.
    pending_single: Option<ItemRef>,
    /// The scene the press was made on: its rows are positions in that view, of no use once it changed.
    scene: super::SceneKey,
}

impl KeysHeld {
    /// The walking direction (not normalized) from the keys held, only while the right button is down (`press`).
    pub(in crate::list) fn walk_direction(self, press: Option<&Press>, camera: &Camera) -> Vec3 {
        if !press.is_some_and(|p| p.button == MouseButton::Right) || self == KeysHeld::default() {
            return Vec3::ZERO;
        }
        let k = self;
        camera.flat_forward() * k.axis(0, 1) + camera.right() * k.axis(3, 2) + vec3(0.0, k.axis(5, 4), 0.0)
    }
}

impl Scape {
    /// A key went down in the landscape; returns whether it was taken (walking keys while the right button is held,
    /// Home, Esc while a road is chosen).
    pub(in crate::list) fn key_pressed(
        &mut self,
        vcx: &mut ViewMut<'_>,
        ks: &Keystroke,
        cx: &mut Context<FileList>,
    ) -> bool {
        let m = ks.modifiers;
        let plain = !(m.control || m.platform || m.alt || m.shift);
        if Key::of(ks) == Some(Key::Home) && plain {
            self.overview(vcx, cx);
            return true;
        }
        if vcx.core.mode() == ViewMode::Fsn && plain && self.arrow_key(vcx, Key::of(ks), cx) {
            return true;
        }
        if Key::of(ks) == Some(Key::Escape) && plain && self.fx.roads.chosen.is_some() {
            self.choose_road(vcx, None, cx);
            return true;
        }
        if Key::of(ks) == Some(Key::Escape) && plain && !self.picked.is_empty() {
            self.picked.clear();
            cx.notify();
            return true;
        }
        let walking = self.drops.press().is_some_and(|p| p.button == MouseButton::Right);
        match KeysHeld::bit(&ks.key) {
            Some(bit) if walking && !(m.control || m.platform || m.alt) => {
                self.rig.keys.0 |= bit;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    pub(in crate::list) fn key_released(&mut self, ks: &Keystroke) {
        if let Some(bit) = KeysHeld::bit(&ks.key) {
            self.rig.keys.0 &= !bit;
        }
    }

    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, cx: &mut Context<FileList>) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        vcx.core.viewport_mut().set_keyboard_focus(false);
        vcx.request(ListRequest::EndTypeAhead);
        if self.map_down(e.button, p) {
            return cx.notify();
        }
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        // The scene is rebuilt on paint: a row of a scene older than the view would name another item (or none).
        let scene = self.scene_key(&vcx.read());
        let current = self.stage.built == Some(scene);
        let owner = self.pick(p).filter(|_| current).map(|b| self.stage.scene.blocks()[b as usize].owner);
        let (shift, pending_single) = (mods.shift, None);
        let mut press = Press { button: e.button, last: p, moved: 0.0, owner, command, shift, pending_single, scene };
        match e.button {
            MouseButton::Left if e.click_count == 2 && !mods.shift && !command && !mods.alt => {
                self.drops.set_press(None);
                match owner {
                    Some(Owner::Row(row)) => {
                        let item = vcx.core.shown().view()[row as usize];
                        vcx.core.sel_mut().select_only(item);
                        vcx.request(ListRequest::OpenSelected);
                    }
                    Some(Owner::Node(node)) => {
                        self.pick_node(vcx, node, false);
                        vcx.request(ListRequest::OpenPicked);
                    }
                    Some(Owner::Behind(i)) => self.open_behind(vcx, i, cx),
                    _ => {}
                }
                return cx.notify();
            }
            MouseButton::Left => {
                if let Some(Owner::Node(node)) = owner {
                    self.pick_node(vcx, node, command || mods.shift);
                } else if let Some(Owner::Row(row)) = owner {
                    self.picked.clear();
                    let item = vcx.core.shown().view()[row as usize];
                    vcx.core.pointer_mut().drag_armed = true;
                    if mods.shift {
                        let p = vcx.core.parts();
                        let (view, sel) = (p.shown.view(), p.sel);
                        sel.select_range(view, row as usize, command);
                    } else if command {
                        vcx.core.sel_mut().toggle(item);
                    } else if vcx.core.sel().is_selected(item) {
                        press.pending_single = Some(vcx.core.content().item_ref(item));
                        vcx.core.sel_mut().set_cursor(Some(item));
                        vcx.core.sel_mut().set_anchor(Some(item));
                    } else {
                        vcx.core.sel_mut().select_only(item);
                    }
                    // The camera does not chase an item the user just clicked.
                    self.follows_cursor(vcx.core);
                }
            }
            MouseButton::Middle => {
                match owner {
                    Some(Owner::Row(row)) => {
                        let item = vcx.core.shown().view()[row as usize];
                        if vcx.core.listing()[item].is_dir() {
                            cx.emit(ListEvent::OpenInNewTab(vcx.item_path(item)));
                        }
                    }
                    Some(Owner::Behind(i)) => self.behind_new_tab(i, cx),
                    _ => {}
                }
                return;
            }
            _ => {}
        }
        self.drops.set_press(Some(press));
        cx.notify();
    }

    fn mouse_move(
        &mut self,
        vcx: &mut ViewMut<'_>,
        p: V2,
        pressed: Option<MouseButton>,
        over: bool,
        cx: &mut Context<FileList>,
    ) {
        vcx.core.pointer_mut().pos = p;
        if self.map_move(p, pressed, cx) {
            return;
        }
        let over = over && !self.in_map(p);
        if let Some(press) = self.drops.press_mut() {
            if pressed == Some(press.button) {
                let d = p - press.last;
                press.last = p;
                press.moved += d.x.abs() + d.y.abs();
                // A press on an item drags the items (GPUI'self drag); everywhere else it turns the view.
                let dragging_items = press.button == MouseButton::Left && matches!(press.owner, Some(Owner::Row(_)));
                if press.moved >= sm::DRAG_THRESHOLD && !dragging_items {
                    self.user_moved();
                    self.rig.camera = self.rig.camera.turned(d.x * sm::LOOK_PER_PIXEL, -d.y * sm::LOOK_PER_PIXEL);
                    cx.notify();
                }
                return;
            }
            // The release happened elsewhere.
            self.drops.set_press(None);
            self.rig.keys = KeysHeld::default();
        }
        let hovered = if over { self.pick(p) } else { None };
        let (road, way) = self.hover_lines(&vcx.read(), p, over && hovered.is_none());
        let roads = &self.fx.roads;
        if (hovered, road, way) != (self.hover.hovered(), roads.hovered, roads.way) {
            self.hover.set_hovered(hovered);
            (self.fx.roads.hovered, self.fx.roads.way) = (road, way);
            cx.notify();
        }
    }

    /// The road (landscape) or the wire (FSN view) under the window point `p` when `free` (a line lies on the
    /// ground: any block under the pointer stands in front of it).
    pub(super) fn hover_lines(&self, vcx: &ViewRead<'_>, p: V2, free: bool) -> (Option<u32>, Option<(u32, usize)>) {
        match free {
            false => (None, None),
            true if vcx.core.mode() == ViewMode::Fsn => (None, self.pick_way(p)),
            true => (self.pick_road(p), None),
        }
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, button: MouseButton, p: V2, cx: &mut Context<FileList>) {
        vcx.core.pointer_mut().drag_armed = false;
        if self.map_up(vcx, button, p, cx) {
            self.drops.set_press(None);
            return;
        }
        let Some(press) = self.drops.press().copied().filter(|pr| pr.button == button) else { return };
        self.drops.set_press(None);
        if press.scene != self.scene_key(&vcx.read()) {
            // The items changed while the button was held: what was pressed is not where it was, so the release
            // selects nothing and opens no menu.
            self.rig.keys = KeysHeld::default();
            return cx.notify();
        }
        let click = press.moved < sm::DRAG_THRESHOLD;
        let plain = !(press.command || press.shift);
        match button {
            MouseButton::Left if click && plain && vcx.core.mode() == ViewMode::Fsn => {
                self.click(vcx, press.owner, press.pending_single, p, cx)
            }
            MouseButton::Left if click => match press.owner {
                Some(Owner::Row(_)) => {
                    if let Some(item) = press.pending_single.and_then(|r| vcx.core.content().resolve(r)) {
                        vcx.core.sel_mut().select_only(item);
                    }
                }
                None if !press.command => {
                    let road = if vcx.core.mode() == ViewMode::Fsn { None } else { self.pick_road(p) };
                    if road.is_none() {
                        vcx.core.sel_mut().clear();
                        self.picked.clear();
                    }
                    if road.is_some() || self.fx.roads.chosen.is_some() {
                        self.choose_road(vcx, road, cx);
                    }
                }
                Some(Owner::Root | Owner::Behind(_)) if !press.command => {
                    vcx.core.sel_mut().clear();
                    self.picked.clear();
                }
                _ => {}
            },
            MouseButton::Right => {
                self.rig.keys = KeysHeld::default();
                if click {
                    match press.owner {
                        Some(Owner::Node(node)) => {
                            if !self.picked.contains(&node) {
                                self.pick_node(vcx, node, false);
                            }
                        }
                        Some(Owner::Row(row)) => {
                            self.picked.clear();
                            let item = vcx.core.shown().view()[row as usize];
                            if vcx.core.sel().is_selected(item) {
                                vcx.core.sel_mut().set_cursor(Some(item));
                            } else {
                                vcx.core.sel_mut().select_only(item);
                            }
                            self.follows_cursor(vcx.core);
                        }
                        _ if !press.command => {
                            vcx.core.sel_mut().clear();
                            self.picked.clear();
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

impl Scape {
    /// A plain click in the FSN view, released on `owner`'s block (pressed on the already selected item
    /// `pending_single`): selects it and flies it to the middle of the view; on a wire, rides along it; on empty
    /// ground, lets the selection go.
    fn click(
        &mut self,
        vcx: &mut ViewMut<'_>,
        owner: Option<Owner>,
        pending_single: Option<ItemRef>,
        p: V2,
        cx: &mut Context<FileList>,
    ) {
        if let Some(item) = pending_single.and_then(|r| vcx.core.content().resolve(r)) {
            vcx.core.sel_mut().select_only(item);
        }
        match owner.and_then(|o| self.stage.scene.block_of(o)) {
            Some(b) => self.go_to(vcx, b, cx),
            None => match self.pick_way(p) {
                Some((road, member)) => self.travel(vcx, road, member, cx),
                None => {
                    vcx.core.sel_mut().clear();
                    self.picked.clear();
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
        let _ = list.update(cx, |l, cx| {
            if l.press_ends_rename(Some(V2::from_point(e.position)), window, cx) {
                l.with_views(cx, |v, vcx, cx| v.scape.mouse_down(vcx, e, cx));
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
        let p = V2::from_point(e.position);
        let _ = list
            .update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.scape.mouse_move(vcx, p, e.pressed_button, over, cx)));
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let p = V2::from_point(e.position);
            let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.scape.mouse_up(vcx, e.button, p, cx)));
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
        let _ = this.update(cx, |l, cx| l.with_views(cx, |v, _, cx| v.scape.dolly(notches, cx)));
        cx.stop_propagation();
    });
}
