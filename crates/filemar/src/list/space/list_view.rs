//! The icicle, treemap and sunburst behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView, ViewTip};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

pub(in crate::list) struct SpaceView;

impl ListView for SpaceView {
    fn enter(&self, _: &mut FileList, _: ViewMode, _: &mut Context<FileList>) {}

    /// Stops the walk of the disk; the tree stays.
    fn leave(&self, list: &mut FileList, _: &mut Window, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, _, _| v.space.leave());
    }

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, vcx, cx| v.space.paint(vcx, b, h, w, cx));
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        let used = list.with_views(cx, |v, vcx, cx| v.space.key_down(vcx, &e.keystroke, cx));
        if used { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn row_at(&self, _: &FileList, _: V2) -> Option<usize> {
        None
    }

    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf], cx: &mut Context<FileList>) -> DragOver {
        list.with_views(cx, |v, vcx, _| {
            let before = v.space.drop_node();
            v.space.forget_drop();
            let target = if vcx.core.body.contains(p) { v.space.drop_target(vcx, p, dragged) } else { None };
            DragOver { target, changed: v.space.drop_node() != before }
        })
    }

    fn drag_left(&self, list: &mut FileList, cx: &mut Context<FileList>) -> bool {
        list.with_views(cx, |v, _, _| v.space.forget_drop())
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        list.read_views(|v, vcx| v.space.context_anchor(vcx))
    }

    fn origin(&self, list: &FileList) -> (f32, f32) {
        (list.core.body.left(), list.core.body.top())
    }

    fn tip(&self, list: &FileList) -> Option<ViewTip> {
        list.read_views(|v, vcx| {
            let (rect, key) = v.space.tip(vcx)?;
            Some(ViewTip { rect, id: ("space_tip", key), text: SharedString::from(v.space.tip_text()) })
        })
    }

    /// The icicle zooms; the treemap and the sunburst own zoom without any.
    fn zoom(&self, list: &mut FileList, larger: bool, cx: &mut Context<FileList>) -> bool {
        list.with_views(cx, |v, vcx, cx| v.space.zoom(vcx, larger, cx));
        true
    }

    fn can_zoom(&self, list: &FileList, _: bool) -> Option<bool> {
        Some(list.core.mode() == ViewMode::Icicle)
    }
}
