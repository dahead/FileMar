//! The library behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView, ViewTip};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

pub(in crate::list) struct LibraryView;

impl ListView for LibraryView {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    /// Shelves being read keep reading and the read ones stay.
    fn leave(&self, _: &mut FileList, _: &mut Window, _: &mut Context<FileList>) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_library(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.library_key_down(&e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn type_ahead(&self, list: &mut FileList, prefix: &str, skip_current: bool, cx: &mut Context<FileList>) -> bool {
        list.library_type_ahead(prefix, skip_current, cx);
        true
    }

    fn row_at(&self, _: &FileList, _: V2) -> Option<usize> {
        None
    }

    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf]) -> DragOver {
        let before = list.library_drop_spot();
        list.library_forget_drop();
        let target = if list.core.body.contains(p) { list.library_drop_target(p, dragged) } else { None };
        DragOver { target, changed: list.library_drop_spot() != before }
    }

    fn drag_left(&self, list: &mut FileList) -> bool {
        list.library_forget_drop()
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        list.library_context_anchor()
    }

    fn origin(&self, list: &FileList) -> (f32, f32) {
        (list.core.body.left(), list.core.body.top())
    }

    fn tip(&self, list: &FileList) -> Option<ViewTip> {
        let (rect, key) = list.library_tip()?;
        Some(ViewTip { rect, id: ("library_tip", key as usize), text: SharedString::from(list.library_tip_text()) })
    }
}
