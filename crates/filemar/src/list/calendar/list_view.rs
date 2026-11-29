//! The calendar behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView, ViewTip};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Calendar;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

impl ListView for Calendar {
    /// Stops the walk of the disk; the table stays.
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

    /// The whole calendar takes drops into its folder.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, _: &[PathBuf], _: &mut Context<FileList>) -> DragOver {
        DragOver {
            target: vcx.core.viewport().body().contains(p).then(|| vcx.core.folder().to_path_buf()),
            changed: false,
        }
    }

    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        self.menu_anchor(vcx)
    }

    fn origin(&self, vcx: &ViewRead<'_>) -> (f32, f32) {
        (vcx.core.viewport().body().left(), vcx.core.viewport().body().top())
    }

    fn tip(&self, vcx: &ViewRead<'_>) -> Option<ViewTip> {
        let (rect, key) = self.tip_spot(vcx)?;
        Some(ViewTip { rect, id: ("calendar_tip", key as usize), text: SharedString::from(self.tip_text(vcx)) })
    }
}
