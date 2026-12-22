//! Mouse and keys in the office. A click uses what it hits: the light switch, the window and the pinboard, which come
//! closer; beside them it leads back to the overview. Dragging looks around, the wheel walks towards what the pointer
//! is on and back, and the pointer resting at the picture's edge turns the viewer, as the arrow keys do. Esc leads
//! back to the overview.

use crate::OfficeView;
use crate::paint::{aspect, gait, in_picture};
use crate::room::Thing;
use crate::viewer::{Stand, Turn};
use filemar_core::keys::Key;
use filemar_ui_base::anim;
use filemar_ui_base::geom::V2;
use filemar_ui_base::keys::Pressed as _;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use filemar_view::view_roles::{KeyUse, ViewKeys};
use gpui::{
    App, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollEvent, Window,
};

/// Lines a wheel scrolls for one notch.
const LINES_PER_NOTCH: f32 = 3.0;
/// Pixels a touchpad scrolls for one notch of a wheel.
const PIXELS_PER_NOTCH: f32 = 60.0;

impl ViewMouse for OfficeView {
    /// The office shows no items, so an open rename has nothing to stay for.
    fn press_to(&mut self, _: &mut ViewMut<'_>, _: &MouseDownEvent, _: &mut App) -> PressTo {
        PressTo::View
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, window: &mut Window, cx: &mut App) {
        window.focus(vcx.core.focus(), cx);
        if e.button == MouseButton::Left {
            self.pointer.press(V2::from_point(e.position), self.viewer.look());
        }
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        if e.pressed_button != Some(MouseButton::Left) {
            // The release was lost, outside the window for example.
            self.pointer.release();
        }
        let area = vcx.core.viewport().body();
        if !over && !self.pointer.drags() {
            self.pointer.left();
            return None;
        }
        let (at, now) = (V2::from_point(e.position), anim::now());
        match self.pointer.moved(at, area, now) {
            Some(look) => self.viewer.look_to(look),
            None => self.viewer.turn_head(in_picture(at, area)),
        }
        if let Some(wait) = self.pointer.turns_in(now) {
            vcx.repaint_after(wait);
        }
        vcx.notify();
        None
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, _: &mut App) -> bool {
        if e.button == MouseButton::Left {
            if let Some(at) = self.pointer.release() {
                self.click(self.thing_at(at, vcx.core.viewport().body()));
            }
            vcx.notify();
        }
        false
    }

    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollEvent, _: &mut App) -> bool {
        let notches = match e.delta {
            ScrollDelta::Lines(d) => d.y / LINES_PER_NOTCH,
            ScrollDelta::Pixels(d) => f32::from(d.y) / PIXELS_PER_NOTCH,
        };
        let area = vcx.core.viewport().body();
        if let Some(sight) = self.sight(V2::from_point(e.position), area) {
            self.viewer.walk(sight.direction, notches, aspect(area), gait(self.motion));
            vcx.notify();
        }
        false
    }
}

impl ViewKeys for OfficeView {
    /// The list's own keys stay off: its rows are not to be seen here.
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        if e.keystroke.modifiers.modified() {
            return KeyUse::Unused;
        }
        let turn = match Key::of(&e.keystroke) {
            Some(Key::ArrowLeft) => Turn::Left,
            Some(Key::ArrowRight) => Turn::Right,
            Some(Key::ArrowUp) => Turn::Up,
            Some(Key::ArrowDown) => Turn::Down,
            Some(Key::Escape) if !self.at_overview() => {
                self.viewer.go(Stand::Overview);
                vcx.notify();
                return KeyUse::Used;
            }
            _ => return KeyUse::Unused,
        };
        if self.viewer.turn(turn) {
            vcx.notify();
        }
        KeyUse::Used
    }
}

impl OfficeView {
    fn at_overview(&self) -> bool {
        self.viewer.stand() == Stand::Overview && self.viewer.is_settled()
    }

    /// Whether a click on `thing` does something from where the viewer is.
    pub(crate) fn uses(&self, thing: Thing) -> bool {
        match thing {
            Thing::LightSwitch | Thing::Window => true,
            Thing::Pinboard => self.viewer.stand() != Stand::Pinboard || !self.viewer.is_settled(),
        }
    }

    /// A click on `thing`, or on something that has no use.
    fn click(&mut self, thing: Option<Thing>) {
        match thing {
            Some(Thing::LightSwitch) => self.room.switch_lamp(),
            Some(Thing::Window) if self.viewer.stand() == Stand::Window => self.viewer.go(Stand::Overview),
            Some(Thing::Window) => self.viewer.go(Stand::Window),
            Some(Thing::Pinboard) => self.viewer.go(Stand::Pinboard),
            None => self.viewer.go(Stand::Overview),
        }
    }
}
