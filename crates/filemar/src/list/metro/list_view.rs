//! The metro map behind [`ListView`].

use super::super::FileList;
use super::super::view::{KeyUse, ListView};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Window};

pub(in crate::list) struct MetroView;

impl ListView for MetroView {
    fn enter(&self, list: &mut FileList, _: ViewMode) {
        list.metro_entered();
    }

    /// Its tree scan keeps running and its map stays.
    fn leave(&self, _: &mut FileList, _: &mut Window) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_metro(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.metro_key_down(&e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    /// The map's stations, unless the board has the keys.
    fn type_ahead(&self, list: &mut FileList, prefix: &str, skip_current: bool, cx: &mut Context<FileList>) -> bool {
        if list.metro_board_keys() {
            return false;
        }
        list.metro_type_ahead(prefix, skip_current, cx);
        list.scape_type_ahead_typed(cx);
        true
    }
}
