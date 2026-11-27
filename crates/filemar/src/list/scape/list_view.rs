//! The landscape and FSN view behind [`ListView`]; when it is left, its scan keeps running and its scene stays, so
//! switching back shows it at once.

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Scape;
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Pixels, Window};
use std::path::PathBuf;

impl ListView for Scape {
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

    fn key_up(&mut self, _: &mut ViewMut<'_>, ks: &Keystroke, _: &mut Context<FileList>) {
        self.key_released(ks);
    }

    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        self.row_under(vcx, p)
    }

    /// The platforms in the 3D scene take drops; the layout is only a stand-in grid.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[PathBuf], _: &mut Context<FileList>) -> DragOver {
        let before = self.drop_block();
        if !vcx.core.body.contains(p) {
            return DragOver { target: None, changed: false };
        }
        vcx.core.drag_scroll(p);
        let target = self.drop_target(vcx, p, dragged);
        DragOver { target, changed: self.drop_block() != before }
    }

    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut Context<FileList>) -> bool {
        self.forget_drop()
    }

    /// The camera moves forward or back.
    fn zoom(&mut self, _: &mut ViewMut<'_>, larger: bool, cx: &mut Context<FileList>) -> bool {
        self.zoom_step(larger, cx);
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, _: bool) -> Option<bool> {
        Some(true)
    }
}

impl FileList {
    pub(in crate::list) fn is_landscape(&self) -> bool {
        matches!(self.core.mode(), ViewMode::Landscape | ViewMode::Fsn)
    }

    pub(in crate::list) fn is_fsn(&self) -> bool {
        self.core.mode() == ViewMode::Fsn
    }

    /// Flies to the bird's-eye view, or back to the overview when the camera is already there.
    pub fn toggle_birds_eye(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.scape.toggle_birds_eye(vcx, cx));
    }

    /// Whether the landscape's camera is in (or flying to) the bird's-eye view.
    pub fn in_birds_eye(&self) -> bool {
        self.read_views(|v, vcx| v.scape.in_birds_eye(vcx))
    }

    /// The number of the FSN view's matches of the filter's text (`None`: not filtering in the FSN view).
    pub fn fsn_found(&self) -> Option<usize> {
        self.read_views(|v, vcx| v.scape.found(vcx))
    }

    /// The names the landscape's scanned subfolders keep in the list while it filters (their matches lie below).
    pub(in crate::list) fn scape_deep_matches(&self) -> std::collections::HashSet<String> {
        self.read_views(|v, vcx| v.scape.deep_matches(vcx))
    }

    /// File operations changed `folders`: the landscape's scanned folders among them are read again.
    pub fn scape_folders_changed(&mut self, folders: &[PathBuf], cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.scape.made_mut().map(|s| s.folders_changed(vcx, folders, cx)));
    }

    pub(in crate::list) fn scape_has_picks(&self) -> bool {
        self.read_views(|v, _| v.scape.has_picks())
    }

    pub(in crate::list) fn scape_picked_paths(&self) -> Vec<(PathBuf, bool)> {
        self.read_views(|v, vcx| v.scape.picked_paths(vcx))
    }

    pub(in crate::list) fn scape_picked_folders(&self) -> usize {
        self.read_views(|v, _| v.scape.picked_folders())
    }

    pub(in crate::list) fn scape_can_prune(&self) -> bool {
        self.read_views(|v, vcx| v.scape.can_prune(vcx))
    }

    pub(in crate::list) fn scape_can_unprune(&self) -> bool {
        self.read_views(|v, vcx| v.scape.can_unprune(vcx))
    }

    pub(in crate::list) fn scape_prune(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.scape.prune(vcx, cx));
    }

    pub(in crate::list) fn scape_unprune(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.scape.unprune(vcx, cx));
    }

    pub(in crate::list) fn scape_has_matches(&self) -> bool {
        self.read_views(|v, vcx| v.scape.has_matches(vcx))
    }

    pub(in crate::list) fn scape_go_to_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.scape.go_to_match(vcx, forward, cx));
    }
}
