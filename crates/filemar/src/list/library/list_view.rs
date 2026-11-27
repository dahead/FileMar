//! The library behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView, ViewTip};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

pub(in crate::list) struct LibraryView;

impl ListView for LibraryView {
    fn enter(&self, _: &mut FileList, _: ViewMode, _: &mut Context<FileList>) {}

    /// Shelves being read keep reading and the read ones stay.
    fn leave(&self, _: &mut FileList, _: &mut Window, _: &mut Context<FileList>) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, vcx, cx| v.library.paint(vcx, b, h, w, cx));
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        let used = list.with_views(cx, |v, vcx, cx| v.library.key_down(vcx, &e.keystroke, cx));
        if used { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn type_ahead(&self, list: &mut FileList, prefix: &str, skip_current: bool, cx: &mut Context<FileList>) -> bool {
        list.with_views(cx, |v, vcx, cx| v.library.type_ahead(vcx, prefix, skip_current, cx));
        true
    }

    fn row_at(&self, _: &FileList, _: V2) -> Option<usize> {
        None
    }

    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf], cx: &mut Context<FileList>) -> DragOver {
        list.with_views(cx, |v, vcx, _| {
            let before = v.library.drop_spot();
            v.library.forget_drop();
            let target = if vcx.core.body.contains(p) { v.library.drop_target(vcx, p, dragged) } else { None };
            DragOver { target, changed: v.library.drop_spot() != before }
        })
    }

    fn drag_left(&self, list: &mut FileList, cx: &mut Context<FileList>) -> bool {
        list.with_views(cx, |v, _, _| v.library.forget_drop())
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        list.read_views(|v, vcx| v.library.context_anchor(vcx))
    }

    fn origin(&self, list: &FileList) -> (f32, f32) {
        (list.core.body.left(), list.core.body.top())
    }

    fn tip(&self, list: &FileList) -> Option<ViewTip> {
        list.read_views(|v, vcx| {
            let (rect, key) = v.library.tip(vcx)?;
            Some(ViewTip { rect, id: ("library_tip", key as usize), text: SharedString::from(v.library.tip_text(vcx)) })
        })
    }
}

impl FileList {
    /// File operations changed `folders`: the shelves of those that are subfolders here are read again.
    pub fn library_folders_changed(&mut self, folders: &[PathBuf], cx: &mut Context<FileList>) {
        self.with_views(cx, |v, vcx, cx| v.library.made_mut().map(|l| l.folders_changed(vcx, folders, cx)));
    }
}
