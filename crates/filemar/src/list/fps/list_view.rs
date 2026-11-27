//! The first-person view behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Fps;
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Pixels, Point, Window};
use std::path::PathBuf;

impl ListView for Fps {
    fn enter(&mut self, _: &mut ViewMut<'_>, from: ViewMode) {
        self.entered(from);
    }

    /// Lets the pointer go and drops the frame image; the counts scan keeps running.
    fn leave(&mut self, _: &mut ViewMut<'_>, window: &mut Window) {
        self.release(window);
    }

    /// A glide or beam that ended does what it was for before the frame is painted.
    fn advance(
        &mut self,
        vcx: &mut ViewMut<'_>,
        _: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut Context<FileList>,
    ) -> FrameInfo {
        let now = crate::anim::now();
        FrameInfo { now, more: self.arrive(vcx, now, cx) }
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

    /// Every key is the room's: the list's own keys stay off.
    fn key_down(
        &mut self,
        vcx: &mut ViewMut<'_>,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<FileList>,
    ) -> KeyUse {
        if self.key_pressed(vcx, e, w, cx) { KeyUse::Used } else { KeyUse::Unused }
    }

    fn key_up(&mut self, _: &mut ViewMut<'_>, ks: &Keystroke, cx: &mut Context<FileList>) {
        self.key_released(ks, cx);
    }

    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<usize> {
        None
    }

    /// The whole room takes drops into its folder.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, _: &[PathBuf], _: &mut Context<FileList>) -> DragOver {
        DragOver { target: vcx.core.body.contains(p).then(|| vcx.core.folder().to_path_buf()), changed: false }
    }

    fn context_anchor(&self, _: &ViewRead<'_>) -> Option<Point<Pixels>> {
        Some(self.menu_anchor())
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
