//! The icicle, treemap and sunburst behind [`ListView`].

use super::super::FileList;
use super::super::view::{KeyUse, ListView};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Window};

pub(in crate::list) struct SpaceView;

impl ListView for SpaceView {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    /// Stops the walk of the disk; the tree stays.
    fn leave(&self, list: &mut FileList, _: &mut Window) {
        list.space_leave();
    }

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_space(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.space_key_down(&e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }
}
