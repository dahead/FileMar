//! The landscape and FSN view behind [`ListView`].

use super::super::FileList;
use super::super::view::{KeyUse, ListView};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Pixels, Window};

pub(in crate::list) struct ScapeView;

impl ListView for ScapeView {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    /// Its scan keeps running and its scene stays: switching back shows it at once.
    fn leave(&self, _: &mut FileList, _: &mut Window) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_landscape(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.scape_key_down(&e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn key_up(&self, list: &mut FileList, ks: &Keystroke, _: &mut Context<FileList>) {
        list.scape_key_up(ks);
    }
}
