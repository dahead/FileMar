//! The mouse in the first-person view. A click into the world captures the pointer (GPUI's pointer lock): from then
//! on moving the mouse looks around without end, the left button fires the held weapon (with Shift, Ctrl or Alt its
//! second task), the wheel switches the weapon, the right button opens the context menu at the crosshair (and frees
//! the pointer), the middle button opens the aimed folder in a new tab. Esc, an open panel, a menu or another window free the pointer again. Where the system cannot
//! capture it, dragging with the left button looks around and a click without moving fires. Clicks on the status
//! bar's breadcrumbs and on open panels work with the free pointer.

use super::{Fps, Overlay};
use crate::model::Task;
use crate::theme as tf;
use filemar_ui_base::geom::V2;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use gpui::App;
use gpui::{
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PointerMotionEvent, ScrollDelta, ScrollWheelEvent,
    Window,
};

/// Pointer travel (pixels) below which a press without pointer lock is a click, not a look.
const CLICK_SLOP: f32 = 4.0;

#[derive(Default)]
pub(crate) struct Look {
    /// The pointer is captured for looking around.
    pub(crate) locked: bool,
    /// Without pointer lock: the left button is down.
    drag: Option<Drag>,
}

/// A look around with the left button held: where the pointer was last and how far it moved since the press.
#[derive(Clone, Copy)]
struct Drag {
    last: V2,
    moved: f32,
}

impl Look {
    /// Frees the pointer.
    pub(crate) fn unlock(&mut self, window: &mut Window) {
        if self.locked {
            self.locked = false;
            window.unlock_pointer();
        }
    }

    /// Frees the pointer when the view lost the keyboard (`focused`), a panel opened or the system ended the lock.
    pub(crate) fn check_lock(&mut self, window: &mut Window, focused: bool, panel: bool) {
        if self.locked && (!window.is_pointer_locked() || !focused || panel) {
            self.unlock(window);
        }
    }
}

impl ViewMouse for Fps {
    /// Whether this list's first-person view holds the pointer captured.
    fn holds_pointer(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == crate::MODE && self.steer.look.locked
    }

    /// The view takes the keyboard itself; an open rename stays as it is.
    fn press_to(&mut self, _: &mut ViewMut<'_>, _: &MouseDownEvent, _: &mut App) -> PressTo {
        PressTo::ViewAlone
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, window: &mut Window, cx: &mut App) {
        window.focus(vcx.core.focus(), cx);
        if self.steer.look.locked && !window.is_pointer_locked() {
            self.steer.look.locked = false;
        }
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if !matches!(self.screen.overlay, Overlay::None) {
            self.panel_click(vcx, p, e.button, cx);
            return;
        }
        if !self.steer.look.locked && e.button == MouseButton::Left && self.screen.hud_click(vcx, p) {
            return;
        }
        match e.button {
            MouseButton::Left if self.steer.look.locked => self.fire_weapon(vcx, task_of(e.modifiers), cx),
            MouseButton::Left if e.click_count == 2 => self.use_aimed(vcx, cx),
            MouseButton::Left => {
                self.screen.captured_once = true;
                if window.lock_pointer() {
                    self.steer.look.locked = true;
                } else {
                    self.steer.look.drag = Some(Drag { last: p, moved: 0.0 });
                }
                vcx.notify();
            }
            MouseButton::Right => {
                self.steer.look.unlock(window);
                let aimed = self.level.aimed_item(&vcx.read(), self.arms.aim);
                super::act::context_menu(vcx, aimed, self.paint.area.center().to_point());
            }
            MouseButton::Middle => {
                super::weapons::open_in_new_tab(vcx, self.level.aimed_item(&vcx.read(), self.arms.aim));
            }
            _ => {}
        }
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, _: bool, cx: &mut App) -> Option<RowsMove> {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if let Some(Drag { last, moved }) = self.steer.look.drag {
            if e.pressed_button != Some(MouseButton::Left) {
                self.steer.look.drag = None;
                return None;
            }
            let d = p - last;
            self.steer.look.drag = Some(Drag { last: p, moved: moved + d.x.abs() + d.y.abs() });
            self.steer.turn_by(vcx, d.x, d.y, cx);
        }
        None
    }

    /// Looking around with the pointer captured.
    fn pointer_motion(&mut self, vcx: &mut ViewMut<'_>, e: &PointerMotionEvent, cx: &mut App) {
        if self.steer.look.locked {
            self.steer.turn_by(vcx, f32::from(e.delta.x), f32::from(e.delta.y), cx);
        }
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, cx: &mut App) -> bool {
        if e.button == MouseButton::Left
            && let Some(drag) = self.steer.look.drag.take()
            && drag.moved < CLICK_SLOP
        {
            self.fire_weapon(vcx, task_of(e.modifiers), cx);
        }
        false
    }

    /// The wheel switches the weapon, or scrolls an open panel.
    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollWheelEvent, _: &mut App) -> bool {
        let lines = match e.delta {
            ScrollDelta::Lines(d) => d.y,
            ScrollDelta::Pixels(d) => f32::from(d.y) / tf::LIST_ROW,
        };
        if matches!(self.screen.overlay, Overlay::None) {
            self.arms.switch(vcx, lines, &mut self.screen);
        } else {
            self.screen.panel_scroll(vcx, lines);
        }
        false
    }
}

/// The task a click fires: the weapon's second one while Shift, Ctrl or Alt is held.
fn task_of(m: gpui::Modifiers) -> Task {
    if m.shift || m.control || m.alt { Task::Second } else { Task::Primary }
}
