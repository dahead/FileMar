//! The mouse of the column view: what happens on the active column goes to the list's own rows (selecting, the
//! rubber band, dragging, the context menu, the wheel). A click on the free ground beside the columns lets the
//! selection go, a right click there opens the context menu of the shown folder.

use super::Columns;
use filemar_ui_base::geom::V2;
use filemar_view::view_cx::{ViewEvent, ViewMut};
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use gpui::{App, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollWheelEvent, Window};

impl ViewMouse for Columns {
    fn press_to(&mut self, _: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut App) -> PressTo {
        if self.active.holds(V2::from_point(e.position)) {
            self.active.press(e);
            return PressTo::Rows;
        }
        PressTo::View
    }

    /// A press on the free ground.
    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut Window, _: &mut App) {
        match e.button {
            MouseButton::Left if !(e.modifiers.control || e.modifiers.platform || e.modifiers.shift) => {
                vcx.core.select().clear();
            }
            MouseButton::Right => {
                vcx.core.select().clear();
                vcx.emit(ViewEvent::ContextMenu(e.position));
            }
            _ => {}
        }
        vcx.notify();
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    fn mouse_move(&mut self, _: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        Some(self.active.mouse_move(e, over).unwrap_or(RowsMove::Exit))
    }

    fn mouse_up(&mut self, _: &mut ViewMut<'_>, e: &MouseUpEvent, _: &mut App) -> bool {
        e.button == MouseButton::Left && self.active.release()
    }

    /// The wheel scrolls the active column's rows where it is over them; with Ctrl it zooms, wherever it is.
    fn wheel(&mut self, _: &mut ViewMut<'_>, e: &ScrollWheelEvent, _: &mut App) -> bool {
        e.modifiers.control || e.modifiers.platform || self.active.holds(V2::from_point(e.position))
    }
}
