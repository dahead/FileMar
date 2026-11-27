//! The first-person view behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Pixels, Point, Window};
use std::path::PathBuf;

pub(in crate::list) struct FpsView;

impl ListView for FpsView {
    fn enter(&self, list: &mut FileList, from: ViewMode, _: &mut Context<FileList>) {
        list.fps_entered(from);
    }

    /// Lets the pointer go and drops the frame image; the counts scan keeps running.
    fn leave(&self, list: &mut FileList, window: &mut Window, _: &mut Context<FileList>) {
        list.fps_release(window);
    }

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_fps(b, h, w, cx);
    }

    /// Every key is the room's: the list's own keys stay off.
    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.fps_key_down(e, w, cx) { KeyUse::Used } else { KeyUse::Unused }
    }

    fn key_up(&self, list: &mut FileList, ks: &Keystroke, cx: &mut Context<FileList>) {
        list.fps_key_up(ks, cx);
    }

    fn row_at(&self, _: &FileList, _: V2) -> Option<usize> {
        None
    }

    /// The whole room takes drops into its folder.
    fn drag_over(&self, list: &mut FileList, p: V2, _: &[PathBuf], _cx: &mut Context<FileList>) -> DragOver {
        DragOver { target: list.core.body.contains(p).then(|| list.core.folder.clone()), changed: false }
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        Some(list.fps_context_anchor())
    }
}
