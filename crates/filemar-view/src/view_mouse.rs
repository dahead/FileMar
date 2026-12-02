//! The views' mouse ([`ViewMouse`]): the app's window-level listeners route GPUI's mouse events to the shown view's
//! methods. What a view hands on goes to the list's own rows: the classic views hand on everything, metro's
//! departures board what lands on it. Presses go over the view's hitbox; moves and releases anywhere (a drag goes on
//! outside the list); the wheel over the hitbox only, and it stops there.

use super::view_cx::{ViewMut, ViewRead};
use gpui::{
    App, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PointerMotionEvent, ScrollWheelEvent, Window,
};

/// Where a press over the view goes ([`ListView::press_to`](ViewMouse::press_to)).
pub enum PressTo {
    /// To the view's `mouse_down`, after an open rename ended (the list takes the keyboard).
    View,
    /// As [`PressTo::View`], but a press on the rename field is left to the field (the view gets nothing).
    ViewOutsideField,
    /// To the view's `mouse_down` as it is: the view takes the keyboard itself, an open rename stays.
    ViewAlone,
    /// To the list's own rows.
    Rows,
    /// Taken already.
    Taken,
}

/// A move the view hands on to the list's own rows.
pub enum RowsMove {
    /// The rows follow the pointer (`left`: a drag with the left button).
    Move { left: bool },
    /// The pointer is neither over the rows nor dragging: their hover ends.
    Exit,
}

/// The mouse of a view (`ListView`'s supertrait), each method called for the shown view only. Every view implements
/// it in its own module (`input.rs`); the defaults take nothing.
pub trait ViewMouse {
    /// Where a press over the view goes (`view_mouse.rs`); before [`Self::mouse_down`]. Default: the view, after an
    /// open rename ended.
    fn press_to(&mut self, _vcx: &mut ViewMut<'_>, _e: &MouseDownEvent, _cx: &mut App) -> PressTo {
        PressTo::View
    }

    /// A press over the view that [`Self::press_to`] gave to the view.
    fn mouse_down(&mut self, _vcx: &mut ViewMut<'_>, _e: &MouseDownEvent, _window: &mut Window, _cx: &mut App) {}

    /// Whether a press of `button` captures the pointer (its moves and release come here also outside the window).
    fn captures(&self, _button: MouseButton) -> bool {
        false
    }

    /// Whether the view holds the pointer captured.
    fn holds_pointer(&self, _vcx: &ViewRead<'_>) -> bool {
        false
    }

    /// The pointer moved anywhere in the window (`over`: over the view); `Some`: the list's own rows take it too.
    fn mouse_move(
        &mut self,
        _vcx: &mut ViewMut<'_>,
        _e: &MouseMoveEvent,
        _over: bool,
        _cx: &mut App,
    ) -> Option<RowsMove> {
        None
    }

    /// Relative motion while the view locked the pointer.
    fn pointer_motion(&mut self, _vcx: &mut ViewMut<'_>, _e: &PointerMotionEvent, _cx: &mut App) {}

    /// A button went up anywhere in the window; returns whether the list's own rows take it too.
    fn mouse_up(&mut self, _vcx: &mut ViewMut<'_>, _e: &MouseUpEvent, _cx: &mut App) -> bool {
        false
    }

    /// The wheel turned over the view; returns whether the list's own rows scroll (or zoom) with it.
    fn wheel(&mut self, _vcx: &mut ViewMut<'_>, _e: &ScrollWheelEvent, _cx: &mut App) -> bool {
        false
    }
}
