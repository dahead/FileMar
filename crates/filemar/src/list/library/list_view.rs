//! The library behind [`ListView`].

use super::super::FileList;
use super::super::view::{KeyUse, ListView};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Window};

pub(in crate::list) struct LibraryView;

impl ListView for LibraryView {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    /// Shelves being read keep reading and the read ones stay.
    fn leave(&self, _: &mut FileList, _: &mut Window) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_library(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.library_key_down(&e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn type_ahead(&self, list: &mut FileList, prefix: &str, skip_current: bool, cx: &mut Context<FileList>) -> bool {
        list.library_type_ahead(prefix, skip_current, cx);
        true
    }
}
