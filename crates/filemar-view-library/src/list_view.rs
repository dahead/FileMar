//! The library behind [`ListView`]; shelves being read when it is left keep reading and the read ones stay.

use super::Library;
use filemar_fs::listing::Row;
use filemar_fs::path::ItemPath;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_parts;
use filemar_view::view_parts::DropView as _;
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange, RenameAt, TipId, ViewTip};
use filemar_view::view_roles::{
    ItemTargets, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries, ViewRename,
};
use gpui::App;
use gpui::{Bounds, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};

impl ViewPaint for Library {
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        b: Bounds<Pixels>,
        _: FrameInfo,
        h: Hitbox,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.paint_frame(vcx, b, h, w, cx);
    }
}

impl ViewKeys for Library {
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        if self.key_pressed(vcx, &e.keystroke) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn type_ahead(&mut self, vcx: &mut ViewMut<'_>, prefix: &str, skip_current: bool, _: &mut App) -> bool {
        self.type_ahead_to(vcx, prefix, skip_current);
        true
    }
}

impl ViewDrop for Library {
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath], _: &mut App) -> DragOver {
        view_parts::track(self, vcx, p, dragged)
    }

    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut App) -> bool {
        self.forget_drop()
    }
}

impl ViewCommands for Library {}

impl ViewLife for Library {
    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => self.changes(vcx, &applied.updated),
            ListChange::FoldersChanged(folders) => self.folders_changed(vcx, folders),
            ListChange::Hidden => {}
        }
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        if let Ok(msg) = msg.downcast::<super::LibraryMsg>() {
            self.take_msg(vcx, *msg);
        }
    }
}

impl ViewQueries for Library {
    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<Row> {
        None
    }

    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        self.menu_anchor(vcx)
    }

    fn chosen_rects(&self, vcx: &ViewRead<'_>) -> Vec<Rect> {
        self.chosen_pieces(vcx)
    }

    fn origin(&self, vcx: &ViewRead<'_>) -> V2 {
        view_parts::body_origin(vcx)
    }

    fn tip(&self, vcx: &ViewRead<'_>) -> Option<ViewTip> {
        let tip = self.tip_spot(vcx)?;
        Some(ViewTip {
            rect: tip.rect,
            id: TipId::new(super::ID, tip.spot.id().number()),
            text: SharedString::from(self.tip_text(vcx)),
        })
    }
}

impl ViewRename for Library {
    fn rename_at(&self, vcx: &ViewRead<'_>, item: filemar_fs::listing::ItemIx) -> RenameAt {
        RenameAt::in_view(self.field_rect(vcx, item))
    }
}

impl ItemTargets for Library {}
