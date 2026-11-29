//! The mouse in the first-person view. A click into the world captures the pointer (GPUI's pointer lock): from then
//! on moving the mouse looks around without end, the left button fires the held weapon (with Shift, Ctrl or Alt its
//! second task), the wheel switches the weapon, the right button opens the context menu at the crosshair (and frees
//! the pointer), the middle button opens the aimed folder in a new tab. Esc, an open panel, a menu or another window free the pointer again. Where the system cannot
//! capture it, dragging with the left button looks around and a click without moving fires. Clicks on the status
//! bar's breadcrumbs and on open panels work with the free pointer.

use super::super::FileList;
use super::super::ListEvent;
use super::super::geom::V2;
use super::Fps;
use super::Overlay;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::fps as tf;
use filemar_core::settings::ViewMode;
use gpui::{
    Context, DispatchPhase, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PointerMotionEvent,
    ScrollDelta, ScrollWheelEvent, WeakEntity, Window,
};

/// Pointer travel (pixels) below which a press without pointer lock is a click, not a look.
const CLICK_SLOP: f32 = 4.0;

#[derive(Default)]
pub(super) struct Look {
    /// The pointer is captured for looking around.
    pub(crate) locked: bool,
    /// Without pointer lock: where the left button went down and how far it moved since.
    drag: Option<(V2, f32)>,
}

impl Fps {
    /// Whether this list's first-person view holds the pointer captured.
    pub(in crate::list) fn holds_pointer(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == ViewMode::Fps && self.steer.look.locked
    }

    /// Frees the pointer.
    pub(super) fn unlock(&mut self, window: &mut Window) {
        if self.steer.look.locked {
            self.steer.look.locked = false;
            window.unlock_pointer();
        }
    }

    /// Frees the pointer when the view lost the keyboard, a panel opened or the system ended the lock.
    pub(super) fn check_lock(&mut self, window: &mut Window, focused: bool) {
        if !self.steer.look.locked {
            return;
        }
        let panel = !matches!(self.screen.overlay, Overlay::None);
        if !window.is_pointer_locked() || !focused || panel {
            self.unlock(window);
        }
    }

    /// Turns and tilts the view by a pointer movement of `(dx, dy)` pixels.
    fn look(&mut self, dx: f32, dy: f32, cx: &mut Context<FileList>) {
        let s = &Shared::get(cx).settings().fps;
        let k = tf::MOUSE_TURN * s.mouse_speed.clamp(1, 10) as f32 / 5.0;
        let dy = if s.invert_y { -dy } else { dy };
        self.steer.player.turn(dx * k);
        self.steer.player.look(-dy * k * 1.2);
        cx.notify();
    }

    fn mouse_down(
        &mut self,
        vcx: &mut ViewMut<'_>,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        window.focus(vcx.core.focus(), cx);
        if self.steer.look.locked && !window.is_pointer_locked() {
            self.steer.look.locked = false;
        }
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if !matches!(self.screen.overlay, Overlay::None) {
            self.panel_click(vcx, p, e.button, e.click_count, cx);
            return;
        }
        if !self.steer.look.locked && e.button == MouseButton::Left && self.hud_click(vcx, p) {
            return;
        }
        let second = second_task(e.modifiers);
        match e.button {
            MouseButton::Left if self.steer.look.locked => self.fire_weapon(vcx, second, cx),
            MouseButton::Left if e.click_count == 2 => self.use_aimed(vcx, cx),
            MouseButton::Left => {
                self.screen.captured_once = true;
                if window.lock_pointer() {
                    self.steer.look.locked = true;
                } else {
                    self.steer.look.drag = Some((p, 0.0));
                }
                cx.notify();
            }
            MouseButton::Right => self.context_menu(vcx, window, cx),
            MouseButton::Middle => {
                if let Some(item) = self.aimed_item(&vcx.read())
                    && vcx.core.listing().item(item).is_dir()
                {
                    cx.emit(ListEvent::OpenInNewTab(vcx.item_path(item)));
                }
            }
            _ => {}
        }
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, cx: &mut Context<FileList>) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if let Some((last, moved)) = self.steer.look.drag {
            if e.pressed_button != Some(MouseButton::Left) {
                self.steer.look.drag = None;
                return;
            }
            let d = p - last;
            self.steer.look.drag = Some((p, moved + d.x.abs() + d.y.abs()));
            self.look(d.x, d.y, cx);
        }
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, button: MouseButton, second: bool, cx: &mut Context<FileList>) {
        if button == MouseButton::Left
            && let Some((_, moved)) = self.steer.look.drag.take()
            && moved < CLICK_SLOP
        {
            self.fire_weapon(vcx, second, cx);
        }
    }
}

/// Whether a click fires the weapon's second task: Shift, Ctrl or Alt is held.
fn second_task(m: gpui::Modifiers) -> bool {
    m.shift || m.control || m.alt
}

/// The window-level mouse listeners of a first-person frame.
pub(in crate::list) fn listen(this: WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.fps.mouse_down(vcx, e, window, cx)));
        if e.button == MouseButton::Left {
            window.capture_pointer(hb.id);
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.fps.mouse_move(vcx, e, cx)));
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &PointerMotionEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let (dx, dy) = (f32::from(e.delta.x), f32::from(e.delta.y));
            let _ = list.update(cx, |l, cx| {
                l.with_views(cx, |v, _, cx| {
                    if v.fps.steer.look.locked {
                        v.fps.look(dx, dy, cx);
                    }
                })
            });
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = list.update(cx, |l, cx| {
                l.with_views(cx, |v, vcx, cx| v.fps.mouse_up(vcx, e.button, second_task(e.modifiers), cx))
            });
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let lines = match e.delta {
            ScrollDelta::Lines(d) => d.y,
            ScrollDelta::Pixels(d) => f32::from(d.y) / tf::LIST_ROW,
        };
        let _ = this.update(cx, |l, cx| {
            l.with_views(cx, |v, _, cx| {
                if matches!(v.fps.screen.overlay, Overlay::None) {
                    v.fps.wheel(lines, cx);
                } else {
                    v.fps.panel_scroll(lines, cx);
                }
            })
        });
        cx.stop_propagation();
    });
}
