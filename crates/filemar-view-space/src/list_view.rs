//! The icicle, treemap and sunburst behind [`ListView`].

use super::Space;
use filemar_core::zoom::ZoomChange;
use filemar_fs::listing::Row;
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::scan_job::OfRun;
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

impl ViewPaint for Space {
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

impl ViewKeys for Space {
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        if self.key_pressed(vcx, &e.keystroke) { KeyUse::Used } else { KeyUse::ListKeys }
    }
}

impl ViewDrop for Space {
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath], _: &mut App) -> DragOver {
        view_parts::track(self, vcx, p, dragged)
    }

    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut App) -> bool {
        self.forget_drop()
    }
}

impl ViewCommands for Space {
    /// The icicle zooms; the treemap and the sunburst own zoom without any.
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, change: ZoomChange, _: &mut App) -> bool {
        match change {
            ZoomChange::Step(step) => self.zoom_step(vcx, step),
            ZoomChange::Reset => self.zoom_reset(vcx),
        }
        true
    }

    fn can_zoom(&self, vcx: &ViewRead<'_>, change: ZoomChange) -> Option<bool> {
        let zooms = crate::SpaceLayout::of(vcx.core.mode()).is_some_and(crate::SpaceLayout::zooms);
        Some(match change {
            ZoomChange::Step(_) => zooms,
            ZoomChange::Reset => zooms && self.zoomed(),
        })
    }
}

impl ViewLife for Space {
    fn on_change(&mut self, _vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _cx: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => self.changes(!applied.is_empty()),
            ListChange::FoldersChanged(_) | ListChange::Hidden => {}
        }
    }

    /// Stops the walk of the disk; the tree stays.
    fn leave(&mut self, _: &mut ViewMut<'_>, _: &mut Window) {
        self.stop_walk();
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        if let Ok(msg) = msg.downcast::<OfRun<super::SpaceMsg>>() {
            self.take_msg(vcx, *msg);
        }
    }
}

impl ViewQueries for Space {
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
        let (rect, piece) = self.tip_spot(vcx)?;
        let id = TipId::new(super::ID, super::tip_number(piece));
        Some(ViewTip { rect, id, text: SharedString::from(self.tip_text()) })
    }

    fn status(&self, vcx: &ViewRead<'_>) -> Option<String> {
        self.status_line(vcx)
    }
}

impl ViewRename for Space {
    fn rename_at(&self, vcx: &ViewRead<'_>, item: filemar_fs::listing::ItemIx) -> RenameAt {
        RenameAt::in_view(self.field_rect(vcx, item))
    }
}

impl ItemTargets for Space {
    fn picks(&self) -> bool {
        self.has_picks()
    }

    fn picked(&self, vcx: &ViewRead<'_>) -> Vec<Item> {
        self.picked_paths(vcx)
    }
}
