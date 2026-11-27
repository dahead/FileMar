//! The metro map behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView, ViewTip};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

pub(in crate::list) struct MetroView;

impl ListView for MetroView {
    fn enter(&self, list: &mut FileList, _: ViewMode) {
        list.metro_entered();
    }

    /// Its tree scan keeps running and its map stays.
    fn leave(&self, _: &mut FileList, _: &mut Window, _: &mut Context<FileList>) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_metro(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.metro_key_down(&e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    /// The map's stations, unless the board has the keys.
    fn type_ahead(&self, list: &mut FileList, prefix: &str, skip_current: bool, cx: &mut Context<FileList>) -> bool {
        if list.metro_board_keys() {
            return false;
        }
        list.metro_type_ahead(prefix, skip_current, cx);
        list.scape_type_ahead_typed(cx);
        true
    }

    fn row_at(&self, list: &FileList, p: V2) -> Option<usize> {
        list.metro_board_row_at(p)
    }

    /// The map's stations take drops; the board's rows are the list's own.
    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf], _cx: &mut Context<FileList>) -> DragOver {
        let before = list.metro_drop_station();
        list.metro_forget_drop();
        let target = match list.metro_board_holds(p) {
            true => list.grid_drop_target(p, dragged, FileList::grid_hit),
            false => list.metro_drop_target(p, dragged),
        };
        DragOver { target, changed: list.metro_drop_station() != before }
    }

    fn drag_left(&self, list: &mut FileList, _cx: &mut Context<FileList>) -> bool {
        list.metro_forget_drop()
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        list.metro_context_anchor()
    }

    fn origin(&self, list: &FileList) -> (f32, f32) {
        list.metro_origin()
    }

    fn tip(&self, list: &FileList) -> Option<ViewTip> {
        let (rect, node) = list.metro_tip()?;
        Some(ViewTip { rect, id: ("metro_tip", node as usize), text: SharedString::from(list.metro_tip_text(node)) })
    }

    /// The map zooms around its middle.
    fn zoom(&self, list: &mut FileList, larger: bool, cx: &mut Context<FileList>) -> bool {
        list.metro_zoom(larger, cx);
        true
    }

    fn can_zoom(&self, _: &FileList, _: bool) -> Option<bool> {
        Some(true)
    }
}
