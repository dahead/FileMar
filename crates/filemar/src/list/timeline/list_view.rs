//! The timeline behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView, ViewTip};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Modifiers, Pixels, SharedString, Window};
use std::path::PathBuf;

pub(in crate::list) struct TimelineView;

impl ListView for TimelineView {
    fn enter(&self, list: &mut FileList, _: ViewMode, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, _, _| v.timeline.entered());
    }

    /// Its folder scan keeps running and its towers stay.
    fn leave(&self, _: &mut FileList, _: &mut Window, _: &mut Context<FileList>) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, vcx, cx| v.timeline.paint(vcx, b, h, w, cx));
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        let used = list.with_views(cx, |v, vcx, cx| v.timeline.key_down(vcx, &e.keystroke, cx));
        if used { KeyUse::Used } else { KeyUse::ListKeys }
    }

    /// Alt went down or up while the list has the focus: the spotlight follows (also over an unfocused list, by the
    /// next pointer move).
    fn modifiers(&self, list: &mut FileList, mods: Modifiers, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, vcx, cx| v.timeline.alt(vcx, mods.alt, cx));
    }

    fn row_at(&self, list: &FileList, p: V2) -> Option<usize> {
        list.read_views(|v, vcx| v.timeline.row_at(vcx, p))
    }

    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf], cx: &mut Context<FileList>) -> DragOver {
        let row_at = |l: &FileList, p| l.read_views(|v, vcx| v.timeline.row_at(vcx, p));
        let target = list.grid_drop_target(p, dragged, row_at);
        let row = list.core.drop_row;
        list.with_views(cx, |v, vcx, _| v.timeline.note_drop(vcx, row));
        DragOver { target, changed: false }
    }

    fn tip(&self, list: &FileList) -> Option<ViewTip> {
        list.read_views(|v, vcx| {
            let (rect, key) = v.timeline.mark_tip(vcx)?;
            let text = SharedString::from(v.timeline.mark_tip_text());
            Some(ViewTip { rect, id: ("timeline_tip", key as usize), text })
        })
    }

    fn item_tip(&self, list: &FileList, item: u32) -> SharedString {
        SharedString::from(list.read_views(|v, vcx| v.timeline.tip_text(vcx, item)))
    }

    /// The lane and cards scale.
    fn zoom(&self, list: &mut FileList, larger: bool, cx: &mut Context<FileList>) -> bool {
        list.with_views(cx, |v, vcx, cx| v.timeline.zoom(vcx, larger, cx));
        true
    }

    fn can_zoom(&self, _: &FileList, _: bool) -> Option<bool> {
        Some(true)
    }
}

impl FileList {
    pub(in crate::list) fn is_timeline(&self) -> bool {
        self.core.mode() == ViewMode::Timeline
    }

    /// The unit the timeline's towers stand in, once there are towers (the status bar shows it).
    pub(in crate::list) fn timeline_unit(&self) -> Option<filemar_core::timeline::TimeUnit> {
        self.read_views(|v, vcx| v.timeline.unit(vcx))
    }
}
