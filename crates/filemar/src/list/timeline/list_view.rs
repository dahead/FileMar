//! The timeline behind [`ListView`]; when it is left, its folder scan keeps running and its towers stay.

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView, ViewTip};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Timeline;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::ItemIx;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Modifiers, Pixels, SharedString, Window};
use std::path::PathBuf;

impl ListView for Timeline {
    fn enter(&mut self, _: &mut ViewMut<'_>, _: ViewMode) {
        self.entered();
    }

    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        b: Bounds<Pixels>,
        _: FrameInfo,
        h: Hitbox,
        w: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        self.paint_frame(vcx, b, h, w, cx);
    }

    fn key_down(
        &mut self,
        vcx: &mut ViewMut<'_>,
        e: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<FileList>,
    ) -> KeyUse {
        if self.key_pressed(vcx, &e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    /// Alt went down or up while the list has the focus: the spotlight follows (also over an unfocused list, by the
    /// next pointer move).
    fn modifiers(&mut self, vcx: &mut ViewMut<'_>, mods: Modifiers, cx: &mut Context<FileList>) {
        self.alt(vcx, mods.alt, cx);
    }

    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        self.row_under(vcx, p)
    }

    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[PathBuf], _: &mut Context<FileList>) -> DragOver {
        let target = vcx.grid_drop_target(p, dragged, |vcx, p| self.row_under(vcx, p));
        let row = vcx.core.viewport().drop_row();
        self.note_drop(vcx, row);
        DragOver { target, changed: false }
    }

    fn tip(&self, vcx: &ViewRead<'_>) -> Option<ViewTip> {
        let (rect, key) = self.mark_tip(vcx)?;
        Some(ViewTip { rect, id: ("timeline_tip", key as usize), text: SharedString::from(self.mark_tip_text()) })
    }

    fn item_tip(&self, vcx: &ViewRead<'_>, item: ItemIx) -> SharedString {
        SharedString::from(self.tip_text(vcx, item))
    }

    /// The lane and cards scale.
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, larger: bool, cx: &mut Context<FileList>) -> bool {
        self.zoom_step(vcx, larger, cx);
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, _: bool) -> Option<bool> {
        Some(true)
    }
}

impl FileList {
    pub(in crate::list) fn is_timeline(&self) -> bool {
        self.core.mode() == ViewMode::Timeline
    }

    /// The unit the timeline's towers stand in, once there are towers (the status bar shows it).
    pub(in crate::list) fn timeline_unit(&self) -> Option<filemar_scenes::timeline::TimeUnit> {
        self.read_views(|v, vcx| v.timeline.unit(vcx))
    }
}
