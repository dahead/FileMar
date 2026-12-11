//! The video view behind [`ListView`](filemar_view::view_roles::ListView). Its mouse is the list's own rows on
//! the tiles' grid: presses, moves, releases and the wheel are all handed on. Its keys are the list's too. Its own
//! are the zoom, which steps through the view's tile widths and keeps the chosen one in the view's section of the
//! settings, the place of the rename field on a tile, and what the hover preview needs: its workers' answers, a
//! repaint for every move of the pointer over a video, and its end when the folder or the view is left.

use super::{PREFS, VideoWall};
use crate::model::TILE_SIZES;
use crate::preview::VideoMsg;
use filemar_core::zoom::ZoomStep;
use filemar_fs::listing::{ItemIx, row_of};
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::theme::metrics as m;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use filemar_view::view_roles::{
    FrameInfo, ItemTargets, ListChange, RenameAt, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries,
    ViewRename,
};
use gpui::Window;
use gpui::{App, Bounds, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollWheelEvent};

impl ViewPaint for VideoWall {
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        _: FrameInfo,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_frame(vcx, bounds, hitbox, window, cx);
    }
}

impl ViewMouse for VideoWall {
    fn press_to(&mut self, _: &mut ViewMut<'_>, _: &MouseDownEvent, _: &mut App) -> PressTo {
        PressTo::Rows
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    /// Hover over the tiles (over a video the pointer's place chooses the still shown), or a drag (the rubber band, the scroll bar) that goes on outside the list.
    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        if self.preview.follows_pointer() {
            vcx.notify();
        }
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

impl ViewKeys for VideoWall {}

impl ViewDrop for VideoWall {}

impl ViewCommands for VideoWall {
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, step: ZoomStep, cx: &mut App) -> bool {
        if let Some(tile) = TILE_SIZES.step(self.prefs.tile(), step) {
            vcx.host().change_views(cx, &mut |views| PREFS.change(views, |p| p.set_tile(tile)));
            self.prefs = PREFS.get(vcx.host().view_sections(cx));
            vcx.notify();
        }
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, step: ZoomStep) -> Option<bool> {
        Some(TILE_SIZES.step(self.prefs.tile(), step).is_some())
    }
}

impl ViewLife for VideoWall {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = PREFS.get(vcx.host().view_sections(cx));
        self.preview.ask_decoders(vcx);
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        if let Ok(msg) = msg.downcast::<VideoMsg>() {
            self.preview.take(vcx, *msg);
        }
    }

    fn on_change(&mut self, _: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(_) => self.preview.folder_left(),
            ListChange::Applied(_) | ListChange::FoldersChanged(_) => {}
        }
    }

    fn leave(&mut self, _: &mut ViewMut<'_>, window: &mut Window) {
        self.preview.release(window);
    }
}

impl ViewQueries for VideoWall {}

impl ItemTargets for VideoWall {}

impl ViewRename for VideoWall {
    /// Along the lower edge of the item's tile, where the hovered tile shows its name.
    fn rename_at(&self, vcx: &ViewRead<'_>, item: ItemIx) -> RenameAt {
        let Some(row) = row_of(vcx.core.shown().view(), item) else { return RenameAt::Hidden };
        let viewport = vcx.core.viewport();
        let tile = viewport.layout().item_rect(row).translate(viewport.origin());
        let height = m::LIST_ROW_HEIGHT - 4.0;
        let field = Rect::from_min_max(
            v2(tile.left() + m::CELL_PAD, tile.bottom() - m::CELL_PAD - height),
            v2(tile.right() - m::CELL_PAD, tile.bottom() - m::CELL_PAD),
        );
        RenameAt::At(field)
    }
}
