//! Mouse and keys of the landscape: a press on an item selects it (Ctrl toggles, Shift extends) and dragging it
//! drags the selection out, a double click opens it; an item found in the subfolders is picked instead (Ctrl or
//! Shift adds), and Esc lets the picked items go; dragging anywhere else turns the view; holding the right
//! button turns the view and lets W/A/S/D (Q/E down and up, Shift faster) walk, a right click without moving opens
//! the context menu; the wheel moves forward and back; Home flies to the overview. A click on a line chooses its
//! road, Esc or a click on empty ground lets it go. In the FSN view a plain click also flies to what it selected, a
//! click on a wire rides along it and the arrow keys step through the tree (`super::fsn`); its overview map takes
//! the presses on it (`super::map`). Other keys are the list's.

use super::fsn::step_of;
use super::map::{MapDrag, MapUp};
use super::picked::Pick;
use super::road::{LineUnder, pick_road, pick_way};
use super::{Scape, ScapeMode};
use crate::model;
use crate::model::{Camera, Owner, Projector, Scene};
use crate::model::{Vec3, vec3};
use crate::theme as sm;
use filemar_core::keys::Key;
use filemar_fs::listing::SelectMode;
use filemar_ui_base::geom::V2;
use filemar_ui_base::keys::Pressed;
use filemar_view::core::ItemRef;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut};
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use gpui::{
    App, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollWheelEvent, Window,
};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;

/// A key that walks while the right button is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WalkKey {
    Forward,
    Back,
    Left,
    Right,
    Down,
    Up,
}

impl WalkKey {
    /// The walking key `key` is: W, S, A, D, Q (down) and E (up).
    fn of(key: Key) -> Option<WalkKey> {
        Some(match key {
            Key::W => WalkKey::Forward,
            Key::S => WalkKey::Back,
            Key::A => WalkKey::Left,
            Key::D => WalkKey::Right,
            Key::Q => WalkKey::Down,
            Key::E => WalkKey::Up,
            _ => return None,
        })
    }

    /// The walking key of keystroke `ks`.
    fn of_stroke(ks: &Keystroke) -> Option<WalkKey> {
        Key::of(ks).and_then(WalkKey::of)
    }
}

/// The walking keys held down.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct KeysHeld {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
    down: bool,
    up: bool,
}

impl KeysHeld {
    fn slot(&mut self, key: WalkKey) -> &mut bool {
        match key {
            WalkKey::Forward => &mut self.forward,
            WalkKey::Back => &mut self.back,
            WalkKey::Left => &mut self.left,
            WalkKey::Right => &mut self.right,
            WalkKey::Down => &mut self.down,
            WalkKey::Up => &mut self.up,
        }
    }

    /// The walking direction (not normalized) from the keys held, only while the right button is down (`press`).
    pub(crate) fn walk_direction(self, press: Option<&Press>, camera: &Camera) -> Vec3 {
        if !press.is_some_and(|p| p.button == MouseButton::Right) || self == KeysHeld::default() {
            return Vec3::ZERO;
        }
        let axis = |pos: bool, neg: bool| f32::from(u8::from(pos)) - f32::from(u8::from(neg));
        camera.flat_forward() * axis(self.forward, self.back)
            + camera.right() * axis(self.right, self.left)
            + vec3(0.0, axis(self.up, self.down), 0.0)
    }

    /// A key went up: it no longer walks.
    pub(super) fn release(&mut self, ks: &Keystroke) {
        if let Some(key) = WalkKey::of_stroke(ks) {
            *self.slot(key) = false;
        }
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

/// The road (landscape) or the wire (FSN view) of `scene` under the window point `p` when `free` (a line lies on
/// the ground: any block under the pointer stands in front of it).
pub(super) fn hover_lines(scene: &Scene, pr: &Projector, mode: ScapeMode, p: V2, free: bool) -> Option<LineUnder> {
    match (free, mode) {
        (false, _) => None,
        (true, ScapeMode::Fsn) => pick_way(scene, pr, p).map(LineUnder::Wire),
        (true, ScapeMode::Landscape) => pick_road(scene, pr, p).map(LineUnder::Road),
    }
}

impl Scape {
    /// A key went down in the landscape; returns whether it was taken (walking keys while the right button is held,
    /// Home, the FSN view's arrow keys, Esc while a road is chosen or items are picked).
    pub(crate) fn key_pressed(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke, cx: &mut App) -> bool {
        let m = ks.modifiers;
        let plain = !(m.control || m.platform || m.alt || m.shift);
        let mode = ScapeMode::ruling(vcx.core.mode());
        if Key::of(ks) == Some(Key::Home) && plain {
            // Flies back to the overview of the shown folder.
            self.rig.fly(mode.overview(&self.stage.scene, self.paint.area), vcx.host().settings(cx));
            vcx.notify();
            return true;
        }
        if mode.navigates_tree()
            && plain
            && let Some(step) = step_of(Key::of(ks))
        {
            vcx.request(ListRequest::EndTypeAhead);
            self.jump(vcx, cx, |scene, _, current| step.take(scene, current));
            return true;
        }
        if Key::of(ks) == Some(Key::Escape) && plain && self.fx.roads.chosen.is_some() {
            self.choose_road(vcx, None, cx);
            return true;
        }
        if Key::of(ks) == Some(Key::Escape) && plain && !self.picked.is_empty() {
            self.picked.clear();
            vcx.notify();
            return true;
        }
        let walking = self.drops.press().is_some_and(|p| p.button == MouseButton::Right);
        match WalkKey::of_stroke(ks) {
            Some(key) if walking && !(m.control || m.platform || m.alt) => {
                *self.rig.keys.slot(key) = true;
                vcx.notify();
                true
            }
            Some(_) | None => false,
        }
    }
}

impl ViewMouse for Scape {
    /// A press on the rename field is the field's.
    fn press_to(&mut self, _: &mut ViewMut<'_>, _: &MouseDownEvent, _: &mut App) -> PressTo {
        PressTo::ViewOutsideField
    }

    fn captures(&self, button: MouseButton) -> bool {
        matches!(button, MouseButton::Left | MouseButton::Right)
    }

    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut Window, _: &mut App) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        vcx.core.viewport_mut().set_keyboard_focus(false);
        vcx.request(ListRequest::EndTypeAhead);
        if self.fsn.map.down(e.button, p) {
            return vcx.notify();
        }
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        // The scene is rebuilt on paint: a row of a scene older than the view would name another item (or none).
        let scene = self.key(&vcx.read());
        let current = self.stage.is_current(scene);
        let owner = self.pick(p).filter(|_| current).map(|b| self.stage.scene[b].owner);
        let (shift, pending_single) = (mods.shift, None);
        let mut press = Press { button: e.button, last: p, moved: 0.0, owner, command, shift, pending_single, scene };
        match e.button {
            MouseButton::Left if e.click_count == 2 && !mods.shift && !command && !mods.alt => {
                self.drops.set_press(None);
                match owner {
                    Some(Owner::Row(row)) => {
                        let item = vcx.core.shown().view()[row];
                        vcx.core.sel_mut().select_only(item);
                        vcx.request(ListRequest::OpenSelected);
                    }
                    Some(Owner::Node(node)) => {
                        self.picked.pick_node(vcx, node, Pick::Alone);
                        vcx.request(ListRequest::OpenSelected);
                    }
                    Some(Owner::Behind(i)) => self.survey.open_behind(vcx, i),
                    Some(Owner::Root) | None => {}
                }
                return vcx.notify();
            }
            MouseButton::Left => {
                if let Some(Owner::Node(node)) = owner {
                    let pick = if command || mods.shift { Pick::Toggle } else { Pick::Alone };
                    self.picked.pick_node(vcx, node, pick);
                } else if let Some(Owner::Row(row)) = owner {
                    self.picked.clear();
                    let item = vcx.core.shown().view()[row];
                    vcx.core.pointer_mut().drag_armed = true;
                    if mods.shift {
                        let p = vcx.core.parts();
                        let (view, sel) = (p.shown.view(), p.sel);
                        let mode = if command { SelectMode::Add } else { SelectMode::Replace };
                        sel.select_range(view, row, mode);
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
                    self.placed.follows_cursor(vcx.core);
                }
            }
            MouseButton::Middle => {
                match owner {
                    Some(Owner::Row(row)) => {
                        let item = vcx.core.shown().view()[row];
                        if vcx.core.listing()[item].is_dir()
                            && let Some(place) = vcx.item_place(item)
                        {
                            vcx.emit(ViewEvent::OpenInNewTab(place));
                        }
                    }
                    Some(Owner::Behind(i)) => self.survey.behind_new_tab(vcx, i),
                    Some(Owner::Root | Owner::Node(_)) | None => {}
                }
                return;
            }
            _ => {}
        }
        self.drops.set_press(Some(press));
        vcx.notify();
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        let (p, pressed) = (V2::from_point(e.position), e.pressed_button);
        vcx.core.pointer_mut().pos = p;
        match self.fsn.map.drag(p, pressed) {
            MapDrag::NotMine => {}
            MapDrag::Pending => return None,
            // A drag on the map: the camera looks at the spot under the pointer.
            MapDrag::Look(spot) => {
                let to = model::fsn_look_at(spot, &self.rig.camera);
                self.rig.user_moved();
                self.rig.camera = to;
                vcx.notify();
                return None;
            }
        }
        let over = over && !self.fsn.map.contains(p);
        if let Some(press) = self.drops.press_mut() {
            if pressed == Some(press.button) {
                let d = p - press.last;
                press.last = p;
                press.moved += d.x.abs() + d.y.abs();
                // A press on an item drags the items (GPUI's drag); everywhere else it turns the view.
                let dragging_items = press.button == MouseButton::Left && matches!(press.owner, Some(Owner::Row(_)));
                if press.moved >= sm::DRAG_THRESHOLD && !dragging_items {
                    self.rig.turn(d.x, d.y);
                    vcx.notify();
                }
                return None;
            }
            // The release happened elsewhere.
            self.drops.set_press(None);
            self.rig.keys = KeysHeld::default();
        }
        let hovered = if over { self.pick(p) } else { None };
        let pr = self.paint.projector(&self.rig.camera);
        let mode = ScapeMode::ruling(vcx.core.mode());
        let line = hover_lines(&self.stage.scene, &pr, mode, p, over && hovered.is_none());
        if (hovered, line) != (self.hover.hovered(), self.fx.roads.under) {
            self.hover.set_hovered(hovered);
            self.fx.roads.under = line;
            vcx.notify();
        }
        None
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, cx: &mut App) -> bool {
        let (button, p) = (e.button, V2::from_point(e.position));
        vcx.core.pointer_mut().drag_armed = false;
        let key = self.key(&vcx.read());
        match self.fsn.map.up(button, p, &self.stage.scene, self.stage.is_current(key)) {
            MapUp::Not => {}
            taken => {
                match taken {
                    MapUp::Platform(b) => self.go_to(vcx, b, cx),
                    MapUp::Look(spot) => {
                        self.rig.fly(model::fsn_look_at(spot, &self.rig.camera), vcx.host().settings(cx));
                        vcx.notify();
                    }
                    MapUp::Not | MapUp::Taken => {}
                }
                self.drops.set_press(None);
                return false;
            }
        }
        let Some(press) = self.drops.press().copied().filter(|pr| pr.button == button) else { return false };
        self.drops.set_press(None);
        if press.scene != key {
            // The items changed while the button was held: what was pressed is not where it was, so the release
            // selects nothing and opens no menu.
            self.rig.keys = KeysHeld::default();
            vcx.notify();
            return false;
        }
        let click = press.moved < sm::DRAG_THRESHOLD;
        let plain = !(press.command || press.shift);
        let mode = ScapeMode::ruling(vcx.core.mode());
        match button {
            MouseButton::Left if click && plain && mode.navigates_tree() => {
                self.click(vcx, press.owner, press.pending_single, p, cx)
            }
            MouseButton::Left if click => match press.owner {
                Some(Owner::Row(_)) => {
                    if let Some(item) = press.pending_single.and_then(|r| vcx.core.content().resolve(r)) {
                        vcx.core.sel_mut().select_only(item);
                    }
                }
                None if !press.command => {
                    let pr = self.paint.projector(&self.rig.camera);
                    let road = match mode {
                        ScapeMode::Fsn => None,
                        ScapeMode::Landscape => pick_road(&self.stage.scene, &pr, p),
                    };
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
                                self.picked.pick_node(vcx, node, Pick::Alone);
                            }
                        }
                        Some(Owner::Row(row)) => {
                            self.picked.clear();
                            let item = vcx.core.shown().view()[row];
                            if vcx.core.sel().is_selected(item) {
                                vcx.core.sel_mut().set_cursor(Some(item));
                            } else {
                                vcx.core.sel_mut().select_only(item);
                            }
                            self.placed.follows_cursor(vcx.core);
                        }
                        _ if !press.command => {
                            vcx.core.sel_mut().clear();
                            self.picked.clear();
                        }
                        _ => {}
                    }
                    vcx.emit(ViewEvent::ContextMenu(p.to_point()));
                }
            }
            _ => {}
        }
        vcx.notify();
        false
    }

    /// The wheel moves the camera along its view.
    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollWheelEvent, _: &mut App) -> bool {
        let notches = match e.delta {
            ScrollDelta::Lines(l) => l.y / LINES_PER_NOTCH,
            ScrollDelta::Pixels(p) => f32::from(p.y) / 50.0,
        };
        self.rig.dolly(notches);
        vcx.notify();
        false
    }
}
