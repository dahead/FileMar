//! The mouse on the metro map: the wheel scrolls (Shift+wheel sideways, Ctrl+wheel zooms around the pointer),
//! dragging pans the map, a double click on a station goes to its folder, a middle click opens it in a new tab, a
//! right click opens the folder's context menu.

use super::super::geom::{V2, v2};
use super::super::{FileList, ListEvent};
use crate::theme::metro as tm;
use filemar_core::metro::StationKind;
use gpui::{
    Context, DispatchPhase, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta,
    ScrollWheelEvent, WeakEntity, Window,
};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;
/// Touchpad travel (pixels) that zooms as much as one wheel notch.
const PIXELS_PER_NOTCH: f32 = 50.0;

/// The left button held down on the map.
#[derive(Clone, Copy)]
struct Press {
    last: V2,
    /// Pointer travel since the press (pixels).
    moved: f32,
}

#[derive(Default)]
pub(super) struct InputState {
    press: Option<Press>,
}

impl FileList {
    fn metro_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let p = V2::from_point(e.position);
        self.pointer.pos = p;
        self.keyboard_focus = false;
        let station = self.metro.station_at(p);
        let path = station
            .map(|s| self.metro.map.stations[s as usize])
            .filter(|st| !matches!(st.kind, StationKind::More(_)))
            .and_then(|st| self.metro_path(st.node));
        match e.button {
            MouseButton::Left if e.click_count == 2 => {
                if let Some(path) = path {
                    self.navigate(path, cx);
                }
            }
            MouseButton::Left => self.metro.input.press = Some(Press { last: p, moved: 0.0 }),
            MouseButton::Middle => {
                if let Some(path) = path {
                    cx.emit(ListEvent::OpenInNewTab(path));
                }
            }
            MouseButton::Right => {
                self.sel.clear();
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    fn metro_mouse_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let p = V2::from_point(e.position);
        self.pointer.pos = p;
        let Some(press) = self.metro.input.press.as_mut() else { return };
        if e.pressed_button != Some(MouseButton::Left) {
            self.metro.input.press = None;
            return;
        }
        let d = p - press.last;
        press.last = p;
        press.moved += d.x.abs() + d.y.abs();
        if press.moved >= tm::DRAG_THRESHOLD {
            let zoom = self.metro.camera.zoom;
            self.metro.camera.pan = self.metro.camera.pan - d * (1.0 / zoom);
            self.metro.clamp_pan();
            cx.notify();
        }
    }

    fn metro_wheel(&mut self, e: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let p = V2::from_point(e.position);
        let (wx, wy) = match e.delta {
            ScrollDelta::Lines(d) => (d.x * tm::WHEEL_STEP / LINES_PER_NOTCH, d.y * tm::WHEEL_STEP / LINES_PER_NOTCH),
            ScrollDelta::Pixels(d) => (f32::from(d.x), f32::from(d.y)),
        };
        if e.modifiers.control || e.modifiers.platform {
            let notches = match e.delta {
                ScrollDelta::Lines(d) => d.y / LINES_PER_NOTCH,
                ScrollDelta::Pixels(d) => f32::from(d.y) / PIXELS_PER_NOTCH,
            };
            if notches != 0.0 {
                self.metro.zoom_at(tm::ZOOM_STEP.powf(notches), p);
                cx.notify();
            }
            return;
        }
        let delta = if e.modifiers.shift && wx == 0.0 { v2(wy, 0.0) } else { v2(wx, wy) };
        let zoom = self.metro.camera.zoom;
        self.metro.camera.pan = self.metro.camera.pan - delta * (1.0 / zoom);
        self.metro.clamp_pan();
        cx.notify();
    }
}

/// The window-level mouse listeners of a metro map frame.
pub(in crate::list) fn listen(this: WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let _ = list.update(cx, |l, cx| l.metro_mouse_down(e, window, cx));
        if e.button == MouseButton::Left {
            window.capture_pointer(hb.id);
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = list.update(cx, |l, cx| l.metro_mouse_move(e, cx));
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
            let _ = list.update(cx, |l, _| l.metro.input.press = None);
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let _ = this.update(cx, |l, cx| l.metro_wheel(e, cx));
        cx.stop_propagation();
    });
}
