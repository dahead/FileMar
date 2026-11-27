//! The platformer behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Plat;
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Pixels, Point, Window};
use std::path::PathBuf;

impl ListView for Plat {
    fn enter(&mut self, vcx: &mut ViewMut<'_>, from: ViewMode) {
        self.entered(vcx, from);
    }

    /// Drops the frame image and the held keys; the folder scan keeps running.
    fn leave(&mut self, _: &mut ViewMut<'_>, window: &mut Window) {
        self.release(window);
    }

    /// Follows the list and moves the character, so a door taken has led to its folder when the frame is painted.
    fn advance(
        &mut self,
        vcx: &mut ViewMut<'_>,
        b: Bounds<Pixels>,
        w: &mut Window,
        cx: &mut Context<FileList>,
    ) -> FrameInfo {
        let now = crate::anim::now();
        FrameInfo { now, more: self.advance_frame(vcx, (b, now), w, cx) }
    }

    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        b: Bounds<Pixels>,
        f: FrameInfo,
        h: Hitbox,
        w: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        self.paint_frame(vcx, (b, f.now, f.more), h, w, cx);
    }

    /// Every key is the level's: the list's own keys stay off.
    fn key_down(
        &mut self,
        vcx: &mut ViewMut<'_>,
        e: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<FileList>,
    ) -> KeyUse {
        if self.key_pressed(vcx, e, cx) { KeyUse::Used } else { KeyUse::Unused }
    }

    fn key_up(&mut self, _: &mut ViewMut<'_>, ks: &Keystroke, cx: &mut Context<FileList>) {
        self.key_released(ks, cx);
    }

    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<usize> {
        None
    }

    /// The whole level takes drops into its folder.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, _: &[PathBuf], _: &mut Context<FileList>) -> DragOver {
        DragOver { target: vcx.core.body.contains(p).then(|| vcx.core.folder().to_path_buf()), changed: false }
    }

    fn context_anchor(&self, _: &ViewRead<'_>) -> Option<Point<Pixels>> {
        Some(self.menu_anchor())
    }
}

/// The view's commands (menu bar, palette, context menu).
impl FileList {
    pub fn is_plat(&self) -> bool {
        self.core.mode() == ViewMode::Platformer
    }

    pub fn plat_show_map(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.plat.show_map(vcx, cx));
    }

    pub fn plat_show_overview(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.plat.show_overview(vcx, cx));
    }

    pub fn plat_show_find(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.plat.show_find(vcx, cx));
    }

    pub fn plat_show_travel(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.plat.show_travel(vcx, cx));
    }

    pub fn plat_show_backpack(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.plat.show_backpack(vcx, cx));
    }

    pub fn plat_pick_up_selection(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.plat.pick_up_selection(vcx, cx));
    }

    pub fn plat_drop_here(&mut self, moving: bool, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.plat.drop_here(vcx, moving, cx));
    }

    pub fn plat_let_go(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, _, cx| v.plat.let_go(cx));
    }

    /// Throws the selected or carried files into the trash.
    pub fn plat_discard(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.plat.discard(vcx, cx));
    }

    /// Whether the view carries files (the backpack is not empty).
    pub fn plat_carries(&self) -> bool {
        self.read_views(|v, vcx| v.plat.carries(vcx))
    }

    /// Whether the view has something to pick up.
    pub fn plat_can_pick_up(&self) -> bool {
        self.read_views(|v, vcx| v.plat.can_pick_up(vcx))
    }

    /// Whether there is something to throw away.
    pub fn plat_can_discard(&self) -> bool {
        self.read_views(|v, vcx| v.plat.can_discard(vcx))
    }
}
