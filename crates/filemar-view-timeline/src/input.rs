//! Mouse and keys of the timeline: a press on a segment selects its item (Ctrl toggles, Shift extends in the
//! skyline's order) and dragging it drags the selection out, a double click opens it (a folder shows its own
//! timeline); dragging across empty sky selects every item of the towers in the range, a click on an axis label
//! every item of its time range (gliding to its start where that lies out of view); the wheel (also with Ctrl)
//! zooms around the pointer, through the units at the ends of the pitch, Shift+wheel and sideways turns scroll
//! along the axis. The arrows along the axis go to the neighboring tower at the same height, the arrows across it
//! up and down a tower; Home / End and Page Up / Page Down go by towers. Other keys are the list's.

use super::Timeline;
use super::frame::Reach;
use super::{Hit, TowersBuild};
use crate::model::{Ix, SkyPos, TowerIx};
use crate::theme as tm;
use filemar_core::keys::Key;
use filemar_fs::listing::Row;
use filemar_fs::listing::SelectMode;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::V2;
use filemar_ui_base::keys::Pressed;
use filemar_view::built::ViewStamp;
use filemar_view::core::ItemRef;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut};
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use gpui::{
    App, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollWheelEvent, Window,
};

/// Where a key moves the keyboard's item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TowerMove {
    /// That many towers along the axis (negative: towards the oldest), keeping the height in the tower.
    Along(isize),
    /// That many segments up its tower (negative: down).
    Across(isize),
    /// To the oldest tower.
    First,
    /// To the newest tower.
    Last,
}

impl TowerMove {
    /// The move of `key` in a view lying `orientation`, where a page is `page` towers.
    fn of(key: Key, orientation: Orientation, page: usize) -> Option<TowerMove> {
        use Orientation::{Horizontal, Vertical};
        Some(match (key, orientation) {
            (Key::ArrowLeft, Horizontal) | (Key::ArrowUp, Vertical) => TowerMove::Along(-1),
            (Key::ArrowRight, Horizontal) | (Key::ArrowDown, Vertical) => TowerMove::Along(1),
            (Key::ArrowDown, Horizontal) | (Key::ArrowLeft, Vertical) => TowerMove::Across(-1),
            (Key::ArrowUp, Horizontal) | (Key::ArrowRight, Vertical) => TowerMove::Across(1),
            (Key::PageUp, _) => TowerMove::Along(-(page as isize)),
            (Key::PageDown, _) => TowerMove::Along(page as isize),
            (Key::Home, _) => TowerMove::First,
            (Key::End, _) => TowerMove::Last,
            _ => return None,
        })
    }
}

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
    on: PressOn,
    /// Ctrl (or Cmd) was held.
    command: bool,
    /// Pressed on an already selected item without modifiers: on release without dragging only it stays selected.
    pending_single: Option<ItemRef>,
    /// The shown items and the build of the towers the press was made on.
    view: ViewStamp,
    towers: TowersBuild,
}

/// What a button went down on.
#[derive(Clone, Copy, PartialEq)]
enum PressOn {
    /// The scroll bar: dragging moves it.
    ScrollBar,
    /// A segment, a label or a cut tower's fade.
    Hit(Hit),
    /// Empty sky (also the dots of a jump, which only have a tooltip): dragging selects a range.
    Sky,
}

impl PressOn {
    /// The segment the press takes.
    fn segment(self) -> Option<SkyPos> {
        match self {
            PressOn::Hit(hit) => hit.segment(),
            PressOn::ScrollBar | PressOn::Sky => None,
        }
    }
}

/// The range being dragged along the axis, in lane positions: from where the drag began to the pointer.
#[derive(Clone, Copy)]
pub(crate) struct DragRange {
    from: f32,
    to: f32,
}

impl DragRange {
    /// The lane positions it covers.
    pub(crate) fn reach(self) -> Reach {
        Reach { lo: self.from.min(self.to), hi: self.from.max(self.to) }
    }
}

#[derive(Default)]
pub(super) struct InputState {
    press: Option<Press>,
    pub(crate) range: Option<DragRange>,
    /// Time of the last edge-scroll step.
    edge_tick: Option<f64>,
}

impl Timeline {
    /// Updates what is under the pointer and the hovered tower's glow (each paint).
    pub(super) fn hover(&mut self, over: bool, pointer: V2, settings: &filemar_core::settings::Settings) {
        let dragging = self.input.press.is_some_and(|p| p.moved >= tm::DRAG_THRESHOLD);
        let hit = if over && !dragging { self.hit(pointer) } else { None };
        self.hover.set_hovered(hit);
        let tower = hit.and_then(Hit::segment).and_then(|pos| self.sky.tower_of(pos));
        let glow = filemar_ui_base::anim::duration(tm::GLOW, settings);
        self.scenery.fx.hover(tower, filemar_ui_base::anim::now(), glow);
    }

    /// Scrolls along while a range is dragged to an edge; returns whether it did (another frame is needed).
    pub(super) fn drag_scroll(&mut self, vcx: &mut ViewMut<'_>) -> bool {
        if self.input.range.is_none() {
            self.input.edge_tick = None;
            return false;
        }
        let now = filemar_ui_base::anim::now();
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
        vcx.core.viewport_mut().scroll_mut().by(f.along_by(d));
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
        range.to = u;
        let Reach { lo: a, hi: b } = range.reach();
        let Some(order) = self.order(&vcx.read()) else { return };
        let towers = self.sky.visible(a, b);
        let items = towers.flat_map(|i| order.by_pos.of(self.sky[i].positions()).iter().copied());
        vcx.core.sel_mut().apply_band(items);
    }

    fn end_press(&mut self, vcx: &mut ViewMut<'_>) {
        self.input.press = None;
        if self.input.range.take().is_some() {
            vcx.core.sel_mut().end_band();
        }
        vcx.core.viewport_mut().scroll_mut().release();
    }

    /// A left click (pressed and released without moving).
    fn click(&mut self, vcx: &mut ViewMut<'_>, press: Press, cx: &gpui::App) {
        match press.on {
            PressOn::Hit(Hit::Segment(_) | Hit::Cut { .. }) => {
                if let Some(item) = press.pending_single.and_then(|r| vcx.core.content().resolve(r)) {
                    vcx.core.sel_mut().select_only(item);
                }
            }
            PressOn::Hit(Hit::Label(stretch)) => {
                if !press.command {
                    vcx.core.sel_mut().clear();
                }
                let Some(order) = self.order(&vcx.read()) else { return };
                let range = self.sky.positions_in(stretch);
                for pos in range {
                    vcx.core.sel_mut().set(order.by_pos[pos], true);
                }
                if let Some(last) = range.last() {
                    let (first, last) = (order.by_pos[range.start()], order.by_pos[last]);
                    vcx.core.sel_mut().set_anchor(Some(first));
                    vcx.core.sel_mut().set_cursor(Some(last));
                    self.follows_cursor(vcx.core);
                    // A range starting out of view (the coarser label kept at the edge) comes into view.
                    if let Some(i) = self.sky.tower_of(range.start()) {
                        self.show_tower(vcx, i, cx);
                    }
                }
            }
            PressOn::Sky | PressOn::Hit(Hit::Gap(_)) if !press.command => vcx.core.sel_mut().clear(),
            PressOn::Sky | PressOn::Hit(Hit::Gap(_)) | PressOn::ScrollBar => {}
        }
    }

    /// A key went down in the timeline; returns whether it was taken (moving through the towers and segments).
    pub(crate) fn key_pressed(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke) -> bool {
        let m = ks.modifiers;
        if m.alt {
            return false;
        }
        let Some(to) = Key::of(ks).and_then(|key| TowerMove::of(key, self.frame.orientation, self.page())) else {
            return false;
        };
        let sky = &self.sky;
        let Some((order, last)) = self.order(&vcx.read()).zip(sky.last_tower()) else { return true };
        vcx.request(ListRequest::EndTypeAhead);
        let current = vcx.core.sel().cursor().and_then(|c| order.pos_of(c));
        let target = match (current.and_then(|pos| Some((pos, sky.tower_of(pos)?))), to) {
            // Without an item to start from: going back starts at the newest tower, anything else at the oldest.
            (None, TowerMove::Along(d)) if d < 0 => sky[last].positions().start(),
            (None, TowerMove::Last) => sky[last].positions().start(),
            (None, TowerMove::Along(_) | TowerMove::Across(_) | TowerMove::First) => SkyPos::default(),
            (Some((pos, i)), TowerMove::Across(d)) => {
                let r = sky[i].positions();
                let level = pos.since(r.start()).saturating_add_signed(d);
                r.start().forward(level.min(r.len() - 1))
            }
            (Some((pos, i)), TowerMove::Along(_) | TowerMove::First | TowerMove::Last) => {
                let tower = match to {
                    TowerMove::Along(d) => TowerIx::new(i.as_usize().saturating_add_signed(d)).min(last),
                    TowerMove::First => TowerIx::default(),
                    TowerMove::Last | TowerMove::Across(_) => last,
                };
                let level = pos.since(sky[i].positions().start());
                let t = sky[tower].positions();
                t.start().forward(level.min(t.len() - 1))
            }
        };
        let item = order.by_pos[target];
        let command = m.control || m.platform;
        if m.shift {
            vcx.core.sel_mut().select_range(
                order.by_pos.as_slice(),
                Row::new(target.as_usize()),
                if command { SelectMode::Add } else { SelectMode::Replace },
            );
        } else if command {
            vcx.core.sel_mut().set_cursor(Some(item));
        } else {
            vcx.core.sel_mut().select_only(item);
        }
        vcx.core.viewport_mut().set_keyboard_focus(true);
        vcx.notify();
        true
    }

    /// Towers in one view.
    fn page(&self) -> usize {
        let f = self.frame;
        ((f.length() / self.sky.pitch().max(1.0)) as usize).max(1)
    }
}

impl ViewMouse for Timeline {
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
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let current = self.current(&vcx.read());
        let on_bar = e.button == MouseButton::Left && vcx.core.viewport_mut().scroll_mut().press(p);
        if on_bar {
            self.stop_glide();
        }
        // The dots of a jump are empty sky to a press (they only have a tooltip).
        let hit = if current && !on_bar { self.hit(p) } else { None };
        let on = match hit {
            _ if on_bar => PressOn::ScrollBar,
            None | Some(Hit::Gap(_)) => PressOn::Sky,
            Some(hit) => PressOn::Hit(hit),
        };
        let mut press = Press {
            button: e.button,
            last: p,
            moved: 0.0,
            on,
            command,
            pending_single: None,
            view: vcx.core.view_stamp(),
            towers: self.towers.placed,
        };
        let order = self.order(&vcx.read());
        let segment = on.segment().zip(order).map(|(pos, o)| (pos, o.by_pos[pos]));
        match e.button {
            MouseButton::Left if on_bar => {}
            MouseButton::Left if e.click_count == 2 && !mods.shift && !command && !mods.alt => {
                if let Some((_, item)) = segment {
                    self.input.press = None;
                    vcx.core.sel_mut().select_only(item);
                    vcx.request(ListRequest::OpenSelected);
                    return vcx.notify();
                }
            }
            MouseButton::Left => match segment {
                Some((pos, item)) => {
                    vcx.core.pointer_mut().drag_armed = true;
                    if mods.shift
                        && let Some(order) = order
                    {
                        vcx.core.sel_mut().select_range(
                            order.by_pos.as_slice(),
                            Row::new(pos.as_usize()),
                            if command { SelectMode::Add } else { SelectMode::Replace },
                        );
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
                None if on == PressOn::Sky => {
                    vcx.core.sel_mut().begin_band(if command { SelectMode::Add } else { SelectMode::Replace })
                }
                None => {}
            },
            MouseButton::Middle => {
                if let Some((_, item)) = segment
                    && vcx.core.listing().item(item).is_dir()
                    && let Some(place) = vcx.item_place(item)
                {
                    vcx.emit(ViewEvent::OpenInNewTab(place));
                }
                return;
            }
            _ => {}
        }
        self.input.press = Some(press);
        vcx.notify();
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        let (p, pressed) = (V2::from_point(e.position), e.pressed_button);
        vcx.core.pointer_mut().pos = p;
        self.alt(vcx, e.modifiers.alt);
        if let Some(press) = self.input.press.as_mut() {
            if pressed == Some(press.button) {
                let d = p - press.last;
                press.last = p;
                press.moved += d.x.abs() + d.y.abs();
                let press = *press;
                if press.on == PressOn::ScrollBar {
                    if vcx.core.viewport_mut().scroll_mut().drag_to(p) {
                        vcx.notify();
                    }
                    return None;
                }
                if press.button == MouseButton::Left && press.on == PressOn::Sky && press.moved >= tm::DRAG_THRESHOLD {
                    if self.input.range.is_none() {
                        let f = self.frame;
                        let start = (f.along(p - d) - f.zero).clamp(0.0, self.sky.length());
                        self.input.range = Some(DragRange { from: start, to: start });
                    }
                    self.update_range(vcx, p);
                    vcx.notify();
                }
                return None;
            }
            // The release happened elsewhere.
            self.end_press(vcx);
        }
        let hit = if over { self.hit(p) } else { None };
        if hit != self.hover.hovered() {
            vcx.notify();
        }
        None
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, cx: &mut App) -> bool {
        let (button, p) = (e.button, V2::from_point(e.position));
        vcx.core.pointer_mut().drag_armed = false;
        let Some(press) = self.input.press.filter(|pr| pr.button == button) else { return false };
        let ranged = self.input.range.is_some();
        self.end_press(vcx);
        let stale = press.view != vcx.core.view_stamp() || press.towers != self.towers.placed;
        if press.on == PressOn::ScrollBar || ranged || stale {
            // Also when the towers were built anew while the button was held: what was pressed is not there.
            {
                vcx.notify();
                return false;
            }
        }
        let click = press.moved < tm::DRAG_THRESHOLD;
        match button {
            MouseButton::Left if click => self.click(vcx, press, cx),
            MouseButton::Right if click => {
                match press.on.segment() {
                    Some(pos) => {
                        let Some(item) = self.order(&vcx.read()).and_then(|o| o.by_pos.get(pos).copied()) else {
                            {
                                vcx.notify();
                                return false;
                            }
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
                vcx.emit(ViewEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        vcx.notify();
        false
    }

    /// The wheel over the view.
    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollWheelEvent, cx: &mut App) -> bool {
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
            return false;
        }
        // A notch moves one tower; touchpads keep their own distance.
        let d = e.delta.pixel_delta(gpui::px(self.sky.pitch().max(8.0) / LINES_PER_NOTCH * 3.0));
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        let along = if dx.abs() > dy.abs() { dx } else { dy };
        self.stop_glide();
        if vcx.core.viewport_mut().scroll_mut().by(f.along_by(along)) {
            vcx.notify();
        }
        false
    }
}
