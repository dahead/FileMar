//! The icicle, treemap and sunburst behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView, ViewTip};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

pub(in crate::list) struct SpaceView;

impl ListView for SpaceView {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    /// Stops the walk of the disk; the tree stays.
    fn leave(&self, list: &mut FileList, _: &mut Window, _: &mut Context<FileList>) {
        list.space_leave();
    }

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_space(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.space_key_down(&e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn row_at(&self, _: &FileList, _: V2) -> Option<usize> {
        None
    }

    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf], _cx: &mut Context<FileList>) -> DragOver {
        let before = list.space_drop_node();
        list.space_forget_drop();
        let target = if list.core.body.contains(p) { list.space_drop_target(p, dragged) } else { None };
        DragOver { target, changed: list.space_drop_node() != before }
    }

    fn drag_left(&self, list: &mut FileList, _cx: &mut Context<FileList>) -> bool {
        list.space_forget_drop()
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        list.space_context_anchor()
    }

    fn origin(&self, list: &FileList) -> (f32, f32) {
        (list.core.body.left(), list.core.body.top())
    }

    fn tip(&self, list: &FileList) -> Option<ViewTip> {
        let (rect, key) = list.space_tip()?;
        Some(ViewTip { rect, id: ("space_tip", key), text: SharedString::from(list.space_tip_text()) })
    }

    /// The icicle zooms; the treemap and the sunburst own zoom without any.
    fn zoom(&self, list: &mut FileList, larger: bool, cx: &mut Context<FileList>) -> bool {
        list.space_zoom(larger, cx);
        true
    }

    fn can_zoom(&self, list: &FileList, _: bool) -> Option<bool> {
        Some(list.core.mode() == ViewMode::Icicle)
    }
}
