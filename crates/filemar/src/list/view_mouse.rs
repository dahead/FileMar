//! The views' mouse on the app's side: the pane's window-level listeners (registered after the shown view painted)
//! end here and are routed to the shown view's [`ViewMouse`] methods; what a view hands on goes to the
//! list's own rows.

use super::FileList;
use crate::app_state::settings_store::SettingsStore;
use crate::list::view_states::ViewStates;
use filemar_ui_base::geom::{V2, v2};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use gpui::{
    App, Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PointerMotionEvent, ScrollDelta,
    ScrollWheelEvent, Window,
};

/// GPUI reports a wheel notch as 3 lines (Linux: its `SCROLL_LINES`; Windows: the system's "lines per notch",
/// 3 by default); filemar's own setting (rows per notch) replaces that.
const GPUI_LINES_PER_NOTCH: f32 = 3.0;

/// Touchpad travel (pixels) that counts as one wheel notch for zooming.
const PIXELS_PER_NOTCH: f32 = 50.0;

/// The classic views' mouse is the list's own rows.
impl ViewMouse for super::view_states::ClassicState {
    fn press_to(&mut self, _: &mut ViewMut<'_>, _: &MouseDownEvent, _: &mut App) -> PressTo {
        PressTo::Rows
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    /// Hover over the rows, or a drag (a band, a column) that goes on outside the list.
    fn mouse_move(&mut self, _: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        let left = e.pressed_button == Some(MouseButton::Left);
        Some(if over || left { RowsMove::Move { left } } else { RowsMove::Exit })
    }

    fn mouse_up(&mut self, _: &mut ViewMut<'_>, e: &MouseUpEvent, _: &mut App) -> bool {
        e.button == MouseButton::Left
    }

    fn wheel(&mut self, _: &mut ViewMut<'_>, _: &ScrollWheelEvent, _: &mut App) -> bool {
        true
    }
}

impl FileList {
    /// A press in the list; returns whether the shown view captures the pointer for this button.
    pub(super) fn view_press(
        &mut self,
        views: &mut ViewStates,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = V2::from_point(e.position);
        let to_view = match self.with_view(views, cx, |v, vcx, cx| v.press_to(vcx, e, cx)) {
            PressTo::Rows => {
                self.mouse_down(views, e, p, window, cx);
                false
            }
            PressTo::Taken => false,
            PressTo::View => {
                self.press_ends_rename(views, None, window, cx);
                true
            }
            PressTo::ViewOutsideField => self.press_ends_rename(views, Some(p), window, cx),
            PressTo::ViewAlone => true,
        };
        if to_view {
            self.with_view(views, cx, |v, vcx, cx| v.mouse_down(vcx, e, window, cx));
        }
        self.read_view(views, |v, _| v.captures(e.button))
    }

    pub(super) fn view_motion(&mut self, views: &mut ViewStates, e: &PointerMotionEvent, cx: &mut Context<Self>) {
        self.with_view(views, cx, |v, vcx, cx| v.pointer_motion(vcx, e, cx));
    }

    pub(super) fn view_move(&mut self, views: &mut ViewStates, e: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) {
        match self.with_view(views, cx, |v, vcx, cx| v.mouse_move(vcx, e, over, cx)) {
            Some(RowsMove::Move { left }) => self.mouse_move(views, V2::from_point(e.position), left, e.modifiers, cx),
            Some(RowsMove::Exit) => self.mouse_exit(cx),
            None => {}
        }
    }

    pub(super) fn view_release(&mut self, views: &mut ViewStates, e: &MouseUpEvent, cx: &mut Context<Self>) {
        if self.with_view(views, cx, |v, vcx, cx| v.mouse_up(vcx, e, cx)) {
            self.mouse_up(views, V2::from_point(e.position), cx);
        }
    }

    pub(super) fn view_wheel(&mut self, views: &mut ViewStates, e: &ScrollWheelEvent, cx: &mut Context<Self>) {
        if !self.with_view(views, cx, |v, vcx, cx| v.wheel(vcx, e, cx)) {
            return;
        }
        // Wheel notches (zoom counts them too); touchpads report pixels.
        let notches = match e.delta {
            ScrollDelta::Lines(l) => l.y / GPUI_LINES_PER_NOTCH,
            ScrollDelta::Pixels(p) => f32::from(p.y) / PIXELS_PER_NOTCH,
        };
        // A notch moves the rows set in the settings; touchpads keep their own pixel distance.
        let notch = self.core.viewport().layout().notch(SettingsStore::read(cx).list.scroll_lines.get());
        let d = e.delta.pixel_delta(gpui::px(notch / GPUI_LINES_PER_NOTCH));
        self.wheel(views, v2(f32::from(d.x), f32::from(d.y)), notches, e.modifiers, cx);
    }
}
