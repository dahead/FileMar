//! The icicle, treemap and sunburst behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView, ViewTip};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Space;
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

impl ListView for Space {
    /// Stops the walk of the disk; the tree stays.
    fn leave(&mut self, _: &mut ViewMut<'_>, _: &mut Window) {
        self.stop_walk();
    }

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

    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<usize> {
        None
    }

    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[PathBuf], _: &mut Context<FileList>) -> DragOver {
        let before = self.drop_node();
        self.forget_drop();
        let target = if vcx.core.viewport().body().contains(p) { self.drop_target(vcx, p, dragged) } else { None };
        DragOver { target, changed: self.drop_node() != before }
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
        Some(ViewTip { rect, id: ("space_tip", key), text: SharedString::from(self.tip_text()) })
    }

    /// The icicle zooms; the treemap and the sunburst own zoom without any.
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, larger: bool, cx: &mut Context<FileList>) -> bool {
        self.zoom_step(vcx, larger, cx);
        true
    }

    fn can_zoom(&self, vcx: &ViewRead<'_>, _: bool) -> Option<bool> {
        Some(vcx.core.mode() == ViewMode::Icicle)
    }
}
