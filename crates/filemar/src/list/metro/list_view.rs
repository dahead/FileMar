//! The metro map behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView, ViewTip};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

pub(in crate::list) struct MetroView;

impl ListView for MetroView {
    fn enter(&self, list: &mut FileList, _: ViewMode, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, _, _| v.metro.entered());
    }

    /// Its tree scan keeps running and its map stays.
    fn leave(&self, _: &mut FileList, _: &mut Window, _: &mut Context<FileList>) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_metro(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        let used = list.with_views(cx, |v, vcx, cx| v.metro.key_down(vcx, &e.keystroke, cx));
        if used { KeyUse::Used } else { KeyUse::ListKeys }
    }

    /// The map's stations, unless the board has the keys.
    fn type_ahead(&self, list: &mut FileList, prefix: &str, skip_current: bool, cx: &mut Context<FileList>) -> bool {
        if list.metro_board_keys() {
            return false;
        }
        list.with_views(cx, |v, vcx, cx| v.metro.type_ahead(vcx, prefix, skip_current, cx));
        list.scape_type_ahead_typed(cx);
        true
    }

    fn row_at(&self, list: &FileList, p: V2) -> Option<usize> {
        list.metro_board_row_at(p)
    }

    /// The map's stations take drops; the board's rows are the list's own.
    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf], cx: &mut Context<FileList>) -> DragOver {
        let board = list.metro_board_holds(p);
        let (before, target) = list.with_views(cx, |v, vcx, _| {
            let before = v.metro.drop_station();
            v.metro.forget_drop();
            (before, if board { None } else { v.metro.drop_target(vcx, p, dragged) })
        });
        let target = if board { list.grid_drop_target(p, dragged, FileList::grid_hit) } else { target };
        DragOver { target, changed: list.read_views(|v, _| v.metro.drop_station()) != before }
    }

    fn drag_left(&self, list: &mut FileList, cx: &mut Context<FileList>) -> bool {
        list.with_views(cx, |v, _, _| v.metro.forget_drop())
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        list.read_views(|v, vcx| v.metro.context_anchor(vcx))
    }

    fn origin(&self, list: &FileList) -> (f32, f32) {
        list.read_views(|v, _| v.metro.origin())
    }

    fn tip(&self, list: &FileList) -> Option<ViewTip> {
        list.read_views(|v, vcx| {
            let (rect, node) = v.metro.tip(vcx)?;
            Some(ViewTip { rect, id: ("metro_tip", node as usize), text: SharedString::from(v.metro.tip_text(node)) })
        })
    }

    /// The map zooms around its middle.
    fn zoom(&self, list: &mut FileList, larger: bool, cx: &mut Context<FileList>) -> bool {
        list.with_views(cx, |v, _, cx| v.metro.zoom(larger, cx));
        true
    }

    fn can_zoom(&self, _: &FileList, _: bool) -> Option<bool> {
        Some(true)
    }
}

impl FileList {
    pub(in crate::list) fn is_metro(&self) -> bool {
        self.core.mode() == ViewMode::Metro
    }
}
