//! The timeline behind [`ListView`].

use super::super::FileList;
use super::super::view::{KeyUse, ListView};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Modifiers, Pixels, Window};

pub(in crate::list) struct TimelineView;

impl ListView for TimelineView {
    fn enter(&self, list: &mut FileList, _: ViewMode) {
        list.timeline_entered();
    }

    /// Its folder scan keeps running and its towers stay.
    fn leave(&self, _: &mut FileList, _: &mut Window) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_timeline(b, h, w, cx);
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        if list.timeline_key_down(&e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    /// Alt went down or up while the list has the focus: the spotlight follows (also over an unfocused list, by the
    /// next pointer move).
    fn modifiers(&self, list: &mut FileList, mods: Modifiers, cx: &mut Context<FileList>) {
        list.timeline_alt(mods.alt, cx);
    }
}
