//! The first-person view behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Fps;
use crate::commands::Cmd;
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
        DragOver {
            target: vcx.core.viewport().body().contains(p).then(|| vcx.core.folder().to_path_buf()),
            changed: false,
        }
    }

    fn context_anchor(&self, _: &ViewRead<'_>) -> Option<Point<Pixels>> {
        Some(self.menu_anchor())
    }

    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: Cmd, cx: &mut Context<FileList>) -> bool {
        match cmd {
            Cmd::FpsAutomap => self.show_automap(vcx, cx),
            Cmd::FpsInventory => self.show_inventory(vcx, cx),
            Cmd::FpsFind => self.show_find(vcx, cx),
            Cmd::FpsTeleport => self.show_teleporters(vcx, cx),
            Cmd::FpsPickUp => self.pick_up_selection(vcx, cx),
            Cmd::FpsDrop(moving) => self.drop_here(vcx, moving, cx),
            Cmd::FpsEmptyInventory => self.let_go(cx),
            _ => return false,
        }
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: Cmd) -> Option<bool> {
        Some(match cmd {
            Cmd::FpsAutomap | Cmd::FpsFind | Cmd::FpsTeleport | Cmd::FpsInventory => true,
            // A selection or an aimed item.
            Cmd::FpsPickUp => self.can_pick_up(vcx),
            // The inventory is not empty.
            Cmd::FpsDrop(_) => self.carries(vcx) && vcx.core.place().kind().takes_items(),
            Cmd::FpsEmptyInventory => self.carries(vcx),
            _ => return None,
        })
    }
}

impl FileList {
    /// Whether this list's first-person view holds the pointer captured.
    pub(crate) fn holds_pointer(&self) -> bool {
        self.read_views(|v, vcx| v.fps.holds_pointer(vcx))
    }
}
