//! The mouse on the metro map: a click on a station selects it (Ctrl toggles, Shift adds), a click on a "+n"
//! unfolds its station, a click on the free ground lets the selection go; the wheel scrolls (Shift+wheel sideways,
//! Ctrl+wheel zooms around the pointer), dragging pans the map, a double click on a station goes to its folder, a
//! middle click opens it in a new tab, a right click opens the context menu of the station (selected first) or of
//! the shown folder. What happens over the departures board and its divider goes to the board first.

use super::super::geom::{V2, v2};
use super::super::{FileList, ListEvent};
use crate::theme::metro as tm;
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
    /// Pressed on the free ground without Ctrl: a click there lets the selection go.
    clears: bool,
}

#[derive(Default)]
pub(super) struct InputState {
    press: Option<Press>,
}

impl InputState {
    /// Where the left button went down, while it is held.
    pub fn pressed(&self) -> Option<V2> {
        self.press.map(|p| p.last)
    }
}

impl FileList {
    fn metro_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.metro_board_down(e, window, cx) {
            return cx.notify();
        }
        window.focus(&self.core.focus, cx);
        if self.rename.is_some() {
            self.finish_rename(true, window, cx);
        }
        self.views.metro.board.focus = false;
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        self.core.keyboard_focus = false;
        self.type_ahead.reset();
        self.metro_sync_items();
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        if e.button == MouseButton::Left
            && let Some(s) = self.views.metro.count_at(p)
        {
            self.metro_unfold_station(s);
            return cx.notify();
        }
        let station = self.views.metro.station_at(p);
        let path = station.and_then(|s| self.metro_path(self.views.metro.map.stations[s as usize].node));
        match (e.button, station) {
            (MouseButton::Left, _) if e.click_count == 2 => {
                if let Some(path) = path.filter(|_| !command && !mods.shift) {
                    self.navigate(path, cx);
                }
            }
            (MouseButton::Left, _) => {
                if let Some(s) = station {
                    self.metro_select(s, command, mods.shift);
                }
                let clears = station.is_none() && !command;
                self.views.metro.input.press = Some(Press { last: p, moved: 0.0, clears });
            }
            (MouseButton::Middle, _) => {
                if let Some(path) = path {
                    cx.emit(ListEvent::OpenInNewTab(path));
                }
            }
            (MouseButton::Right, Some(s)) => {
                if !self.metro_selected(s) {
                    self.metro_select(s, false, false);
                }
                self.views.metro.cursor = Some(self.views.metro.map.stations[s as usize].node);
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            (MouseButton::Right, None) => {
                self.metro_clear_selection();
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    fn metro_mouse_move(&mut self, e: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) {
        if self.metro_board_move(e, over, cx) {
            return;
        }
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        let Some(press) = self.views.metro.input.press.as_mut() else {
            let hovered = if over { self.views.metro.station_at(p) } else { None };
            if hovered != self.views.metro.hovered {
                self.views.metro.hovered = hovered;
                cx.notify();
            } else if hovered.is_some() {
                // The tooltip waits for the pointer to rest.
                cx.notify();
            }
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.views.metro.input.press = None;
            return;
        }
        let d = p - press.last;
        press.last = p;
        press.moved += d.x.abs() + d.y.abs();
        if press.moved >= tm::DRAG_THRESHOLD {
            let zoom = self.views.metro.camera.zoom;
            self.views.metro.camera.pan = self.views.metro.camera.pan - d * (1.0 / zoom);
            self.views.metro.clamp_pan();
            cx.notify();
        }
    }

    /// The left button went up at `p`: a click on the free ground lets the selection go.
    fn metro_mouse_up(&mut self, p: V2, cx: &mut Context<Self>) {
        if self.metro_board_up(p, cx) {
            return;
        }
        let Some(press) = self.views.metro.input.press.take() else { return };
        if press.clears && press.moved < tm::DRAG_THRESHOLD {
            self.metro_clear_selection();
            cx.notify();
        }
    }

    fn metro_wheel(&mut self, e: &ScrollWheelEvent, cx: &mut Context<Self>) {
        if self.metro_board_wheel(e, cx) {
            return;
        }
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
                self.views.metro.zoom_at(tm::ZOOM_STEP.powf(notches), p);
                cx.notify();
            }
            return;
        }
        let delta = if e.modifiers.shift && wx == 0.0 { v2(wy, 0.0) } else { v2(wx, wy) };
        let zoom = self.views.metro.camera.zoom;
        self.views.metro.camera.pan = self.views.metro.camera.pan - delta * (1.0 / zoom);
        self.views.metro.clamp_pan();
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
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            let over = hb.is_hovered(window);
            let _ = list.update(cx, |l, cx| l.metro_mouse_move(e, over, cx));
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
            let p = V2::from_point(e.position);
            let _ = list.update(cx, |l, cx| l.metro_mouse_up(p, cx));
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
