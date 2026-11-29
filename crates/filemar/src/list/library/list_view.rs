//! The library behind [`ListView`]; shelves being read when it is left keep reading and the read ones stay.

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView, ViewTip};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Library;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

impl ListView for Library {
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        b: Bounds<Pixels>,
        _: FrameInfo,
        h: Hitbox,
        w: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        self.paint_frame(vcx, b, h, w, cx);
    }

    fn key_down(
        &mut self,
        vcx: &mut ViewMut<'_>,
        e: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<FileList>,
    ) -> KeyUse {
        if self.key_pressed(vcx, &e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn type_ahead(
        &mut self,
        vcx: &mut ViewMut<'_>,
        prefix: &str,
        skip_current: bool,
        cx: &mut Context<FileList>,
    ) -> bool {
        self.type_ahead_to(vcx, prefix, skip_current, cx);
        true
    }

    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<usize> {
        None
    }

    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[PathBuf], _: &mut Context<FileList>) -> DragOver {
        let before = self.drop_spot();
        self.forget_drop();
        let target = if vcx.core.viewport().body().contains(p) { self.drop_target(vcx, p, dragged) } else { None };
        DragOver { target, changed: self.drop_spot() != before }
    }

    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut Context<FileList>) -> bool {
        self.forget_drop()
    }

    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        self.menu_anchor(vcx)
    }

    fn origin(&self, vcx: &ViewRead<'_>) -> (f32, f32) {
        (vcx.core.viewport().body().left(), vcx.core.viewport().body().top())
    }

    fn tip(&self, vcx: &ViewRead<'_>) -> Option<ViewTip> {
        let (rect, key) = self.tip_spot(vcx)?;
        Some(ViewTip { rect, id: ("library_tip", key as usize), text: SharedString::from(self.tip_text(vcx)) })
    }
}

impl FileList {
    /// File operations changed `folders`: the shelves of those that are subfolders here are read again.
    pub(crate) fn library_folders_changed(&mut self, folders: &[PathBuf], cx: &mut Context<FileList>) {
        self.with_views(cx, |v, vcx, cx| v.library.made_mut().map(|l| l.folders_changed(vcx, folders, cx)));
    }
}
