//! The mouse in the first-person view. A click into the world captures the pointer (GPUI's pointer lock): from then
//! on moving the mouse looks around without end, the left button fires the held weapon (with Shift, Ctrl or Alt its
//! second task), the wheel switches the weapon, the right button opens the context menu at the crosshair (and frees
//! the pointer), the middle button opens the aimed folder in a new tab. Esc, an open panel, a menu or another window free the pointer again. Where the system cannot
//! capture it, dragging with the left button looks around and a click without moving fires. Clicks on the status
//! bar's breadcrumbs and on open panels work with the free pointer.

use super::super::FileList;
use super::super::ListEvent;
use super::super::geom::V2;
use super::Overlay;
use crate::shared::Shared;
use crate::theme::fps as tf;
use gpui::{
    Context, DispatchPhase, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PointerMotionEvent,
    ScrollDelta, ScrollWheelEvent, WeakEntity, Window,
};

/// Pointer travel (pixels) below which a press without pointer lock is a click, not a look.
const CLICK_SLOP: f32 = 4.0;

#[derive(Default)]
pub(super) struct Look {
    /// The pointer is captured for looking around.
    pub locked: bool,
    /// Without pointer lock: where the left button went down and how far it moved since.
    drag: Option<(V2, f32)>,
}

impl FileList {
    /// Whether this list's first-person view holds the pointer captured.
    pub fn holds_pointer(&self) -> bool {
        self.core.mode() == super::super::ViewMode::Fps && self.views.fps.look.locked
    }

    /// Frees the pointer.
    pub(super) fn fps_unlock(&mut self, window: &mut Window) {
        if self.views.fps.look.locked {
            self.views.fps.look.locked = false;
            window.unlock_pointer();
        }
    }

    /// Frees the pointer when the view lost the keyboard, a panel opened or the system ended the lock.
    pub(super) fn fps_check_lock(&mut self, window: &mut Window, focused: bool) {
        if !self.views.fps.look.locked {
            return;
        }
        let panel = !matches!(self.views.fps.overlay, Overlay::None);
        if !window.is_pointer_locked() || !focused || panel {
            self.fps_unlock(window);
        }
    }

    /// Turns and tilts the view by a pointer movement of `(dx, dy)` pixels.
    fn fps_look(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        let s = &Shared::get(cx).settings.fps;
        let k = tf::MOUSE_TURN * s.mouse_speed.clamp(1, 10) as f32 / 5.0;
        let dy = if s.invert_y { -dy } else { dy };
        self.views.fps.player.turn(dx * k);
        self.views.fps.player.look(-dy * k * 1.2);
        cx.notify();
    }

    fn fps_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.core.focus, cx);
        if self.views.fps.look.locked && !window.is_pointer_locked() {
            self.views.fps.look.locked = false;
        }
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        if !matches!(self.views.fps.overlay, Overlay::None) {
            self.fps_panel_click(p, e.button, e.click_count, cx);
            return;
        }
        if !self.views.fps.look.locked && e.button == MouseButton::Left && self.fps_hud_click(p, cx) {
            return;
        }
        let second = second_task(e.modifiers);
        match e.button {
            MouseButton::Left if self.views.fps.look.locked => self.fps_fire_weapon(second, cx),
            MouseButton::Left if e.click_count == 2 => self.fps_use(cx),
            MouseButton::Left => {
                self.views.fps.captured_once = true;
                if window.lock_pointer() {
                    self.views.fps.look.locked = true;
                } else {
                    self.views.fps.look.drag = Some((p, 0.0));
                }
                cx.notify();
            }
            MouseButton::Right => self.fps_context_menu(window, cx),
            MouseButton::Middle => {
                if let Some(item) = self.views.fps.aim.and_then(|t| self.fps_target_item(t))
                    && self.core.listing.item(item as usize).is_dir()
                {
                    cx.emit(ListEvent::OpenInNewTab(self.item_path(item as usize)));
                }
            }
            _ => {}
        }
    }

    fn fps_mouse_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        if let Some((last, moved)) = self.views.fps.look.drag {
            if e.pressed_button != Some(MouseButton::Left) {
                self.views.fps.look.drag = None;
                return;
            }
            let d = p - last;
            self.views.fps.look.drag = Some((p, moved + d.x.abs() + d.y.abs()));
            self.fps_look(d.x, d.y, cx);
        }
    }

    fn fps_mouse_up(&mut self, button: MouseButton, second: bool, cx: &mut Context<Self>) {
        if button == MouseButton::Left
            && let Some((_, moved)) = self.views.fps.look.drag.take()
            && moved < CLICK_SLOP
        {
            self.fps_fire_weapon(second, cx);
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
        let _ = list.update(cx, |l, cx| l.fps_mouse_down(e, window, cx));
        if e.button == MouseButton::Left {
            window.capture_pointer(hb.id);
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = list.update(cx, |l, cx| l.fps_mouse_move(e, cx));
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &PointerMotionEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let (dx, dy) = (f32::from(e.delta.x), f32::from(e.delta.y));
            let _ = list.update(cx, |l, cx| {
                if l.views.fps.look.locked {
                    l.fps_look(dx, dy, cx);
                }
            });
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = list.update(cx, |l, cx| l.fps_mouse_up(e.button, second_task(e.modifiers), cx));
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
            if matches!(l.views.fps.overlay, Overlay::None) {
                l.fps_wheel(lines, cx);
            } else {
                l.fps_panel_scroll(lines, cx);
            }
        });
        cx.stop_propagation();
    });
}
