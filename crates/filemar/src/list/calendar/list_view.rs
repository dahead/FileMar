//! The calendar behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView, ViewTip};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

pub(in crate::list) struct CalendarView;

impl ListView for CalendarView {
    fn enter(&self, _: &mut FileList, _: ViewMode, _: &mut Context<FileList>) {}

    /// Stops the walk of the disk; the table stays.
    fn leave(&self, list: &mut FileList, _: &mut Window, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, _, _| v.calendar.leave());
    }

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, vcx, cx| v.calendar.paint(vcx, b, h, w, cx));
    }

    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        let used = list.with_views(cx, |v, vcx, cx| v.calendar.key_down(vcx, &e.keystroke, cx));
        if used { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn row_at(&self, _: &FileList, _: V2) -> Option<usize> {
        None
    }

    /// The whole calendar takes drops into its folder.
    fn drag_over(&self, list: &mut FileList, p: V2, _: &[PathBuf], _cx: &mut Context<FileList>) -> DragOver {
        DragOver { target: list.core.body.contains(p).then(|| list.core.folder.clone()), changed: false }
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        list.read_views(|v, vcx| v.calendar.context_anchor(vcx))
    }

    fn origin(&self, list: &FileList) -> (f32, f32) {
        (list.core.body.left(), list.core.body.top())
    }

    fn tip(&self, list: &FileList) -> Option<ViewTip> {
        list.read_views(|v, vcx| {
            let (rect, key) = v.calendar.tip(vcx)?;
            Some(ViewTip {
                rect,
                id: ("calendar_tip", key as usize),
                text: SharedString::from(v.calendar.tip_text(vcx)),
            })
        })
    }
}
