//! The timeline behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView, ViewTip};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Modifiers, Pixels, SharedString, Window};
use std::path::PathBuf;

pub(in crate::list) struct TimelineView;

impl ListView for TimelineView {
    fn enter(&self, list: &mut FileList, _: ViewMode, _: &mut Context<FileList>) {
        list.timeline_entered();
    }

    /// Its folder scan keeps running and its towers stay.
    fn leave(&self, _: &mut FileList, _: &mut Window, _: &mut Context<FileList>) {}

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

    fn row_at(&self, list: &FileList, p: V2) -> Option<usize> {
        list.timeline_row_at(p)
    }

    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf], _cx: &mut Context<FileList>) -> DragOver {
        let target = list.grid_drop_target(p, dragged, FileList::timeline_row_at);
        list.timeline_note_drop(list.core.drop_row);
        DragOver { target, changed: false }
    }

    fn tip(&self, list: &FileList) -> Option<ViewTip> {
        let (rect, key) = list.timeline_mark_tip()?;
        Some(ViewTip {
            rect,
            id: ("timeline_tip", key as usize),
            text: SharedString::from(list.timeline_mark_tip_text()),
        })
    }

    fn item_tip(&self, list: &FileList, item: u32) -> SharedString {
        SharedString::from(list.timeline_tip_text(item))
    }

    /// The lane and cards scale.
    fn zoom(&self, list: &mut FileList, larger: bool, cx: &mut Context<FileList>) -> bool {
        list.timeline_zoom(larger, cx);
        true
    }

    fn can_zoom(&self, _: &FileList, _: bool) -> Option<bool> {
        Some(true)
    }
}
