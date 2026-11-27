//! The platformer behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Pixels, Point, Window};
use std::path::PathBuf;

pub(in crate::list) struct PlatView;

impl ListView for PlatView {
    fn enter(&self, list: &mut FileList, from: ViewMode, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, vcx, _| v.plat.entered(vcx, from));
    }

    /// Drops the frame image and the held keys; the folder scan keeps running.
    fn leave(&self, list: &mut FileList, window: &mut Window, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, _, _| v.plat.release(window));
    }

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        let now = crate::anim::now();
        let moving = list.with_views(cx, |v, vcx, cx| v.plat.advance(vcx, (b, now), w, cx));
        list.with_views(cx, |v, vcx, cx| v.plat.paint(vcx, (b, now, moving), h, w, cx));
    }

    /// Every key is the level's: the list's own keys stay off.
    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        let used = list.with_views(cx, |v, vcx, cx| v.plat.key_down(vcx, e, cx));
        if used { KeyUse::Used } else { KeyUse::Unused }
    }

    fn key_up(&self, list: &mut FileList, ks: &Keystroke, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, _, cx| v.plat.key_up(ks, cx));
    }

    fn row_at(&self, _: &FileList, _: V2) -> Option<usize> {
        None
    }

    /// The whole level takes drops into its folder.
    fn drag_over(&self, list: &mut FileList, p: V2, _: &[PathBuf], _cx: &mut Context<FileList>) -> DragOver {
        DragOver { target: list.core.body.contains(p).then(|| list.core.folder.clone()), changed: false }
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        Some(list.read_views(|v, _| v.plat.context_anchor()))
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
