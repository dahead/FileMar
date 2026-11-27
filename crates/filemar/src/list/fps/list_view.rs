//! The first-person view behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, KeyUse, ListView};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Pixels, Point, Window};
use std::path::PathBuf;

pub(in crate::list) struct FpsView;

impl ListView for FpsView {
    fn enter(&self, list: &mut FileList, from: ViewMode, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, _, _| v.fps.entered(from));
    }

    /// Lets the pointer go and drops the frame image; the counts scan keeps running.
    fn leave(&self, list: &mut FileList, window: &mut Window, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, _, _| v.fps.release(window));
    }

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        let now = crate::anim::now();
        let arrived = list.with_views(cx, |v, vcx, cx| v.fps.arrive(vcx, now, cx));
        list.with_views(cx, |v, vcx, cx| v.fps.paint(vcx, (b, now, arrived), h, w, cx));
    }

    /// Every key is the room's: the list's own keys stay off.
    fn key_down(&self, list: &mut FileList, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<FileList>) -> KeyUse {
        let used = list.with_views(cx, |v, vcx, cx| v.fps.key_down(vcx, e, w, cx));
        if used { KeyUse::Used } else { KeyUse::Unused }
    }

    fn key_up(&self, list: &mut FileList, ks: &Keystroke, cx: &mut Context<FileList>) {
        list.with_views(cx, |v, _, cx| v.fps.key_up(ks, cx));
    }

    fn row_at(&self, _: &FileList, _: V2) -> Option<usize> {
        None
    }

    /// The whole room takes drops into its folder.
    fn drag_over(&self, list: &mut FileList, p: V2, _: &[PathBuf], _cx: &mut Context<FileList>) -> DragOver {
        DragOver { target: list.core.body.contains(p).then(|| list.core.folder.clone()), changed: false }
    }

    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        Some(list.read_views(|v, _| v.fps.context_anchor()))
    }
}

/// The view's commands (menu bar, palette, context menu).
impl FileList {
    pub fn is_fps(&self) -> bool {
        self.core.mode() == ViewMode::Fps
    }

    pub fn fps_show_automap(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.fps.show_automap(vcx, cx));
    }

    pub fn fps_show_inventory(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.fps.show_inventory(vcx, cx));
    }

    pub fn fps_show_find(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.fps.show_find(vcx, cx));
    }

    pub fn fps_show_teleporters(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.fps.show_teleporters(vcx, cx));
    }

    pub fn fps_pick_up_selection(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.fps.pick_up_selection(vcx, cx));
    }

    pub fn fps_drop_here(&mut self, moving: bool, cx: &mut Context<Self>) {
        self.with_views(cx, |v, vcx, cx| v.fps.drop_here(vcx, moving, cx));
    }

    pub fn fps_let_go(&mut self, cx: &mut Context<Self>) {
        self.with_views(cx, |v, _, cx| v.fps.let_go(cx));
    }

    /// Whether this list's first-person view holds the pointer captured.
    pub fn holds_pointer(&self) -> bool {
        self.read_views(|v, vcx| v.fps.holds_pointer(vcx))
    }

    /// Whether the view carries files (the inventory is not empty).
    pub fn fps_carries(&self) -> bool {
        self.read_views(|v, vcx| v.fps.carries(vcx))
    }

    /// Whether the view has something to pick up (a selection or an aimed item).
    pub fn fps_can_pick_up(&self) -> bool {
        self.read_views(|v, vcx| v.fps.can_pick_up(vcx))
    }
}
