//! The landscape and FSN view behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Pixels, Window};
use std::path::PathBuf;

pub(in crate::list) struct ScapeView;

impl ListView for ScapeView {
    fn enter(&self, _: &mut FileList, _: ViewMode, _: &mut Context<FileList>) {}

    /// Its scan keeps running and its scene stays: switching back shows it at once.
    fn leave(&self, _: &mut FileList, _: &mut Window, _: &mut Context<FileList>) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_landscape(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.scape_key_down(&e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn key_up(&self, list: &mut FileList, ks: &Keystroke, _: &mut Context<FileList>) {
        list.scape_key_up(ks);
    }

    fn row_at(&self, list: &FileList, p: V2) -> Option<usize> {
        list.scape_row_at(p)
    }

    /// The platforms in the 3D scene take drops; the layout is only a stand-in grid.
    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf], _cx: &mut Context<FileList>) -> DragOver {
        let before = list.scape_drop_block();
        if !list.core.body.contains(p) {
            return DragOver { target: None, changed: false };
        }
        list.drag_scroll(p);
        let target = list.scape_drop_target(p, dragged);
        DragOver { target, changed: list.scape_drop_block() != before }
    }

    fn drag_left(&self, list: &mut FileList, _cx: &mut Context<FileList>) -> bool {
        list.scape_forget_drop()
    }

    /// The camera moves forward or back.
    fn zoom(&self, list: &mut FileList, larger: bool, cx: &mut Context<FileList>) -> bool {
        list.scape_zoom(larger, cx);
        true
    }

    fn can_zoom(&self, _: &FileList, _: bool) -> Option<bool> {
        Some(true)
    }
}
