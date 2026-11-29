//! The platformer behind [`ListView`].

use super::super::FileList;
use super::super::geom::V2;
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Plat;
use crate::commands::Cmd;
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
            Cmd::PlatMap => self.show_map(vcx, cx),
            Cmd::PlatOverview => self.show_overview(vcx, cx),
            Cmd::PlatFind => self.show_find(vcx, cx),
            Cmd::PlatTravel => self.show_travel(vcx, cx),
            Cmd::PlatBackpack => self.show_backpack(vcx, cx),
            Cmd::PlatPickUp => self.pick_up_selection(vcx, cx),
            Cmd::PlatDrop(moving) => self.drop_here(vcx, moving, cx),
            Cmd::PlatEmptyBackpack => self.let_go(cx),
            // Throws the selected or carried files into the trash.
            Cmd::PlatThrowAway => self.discard(vcx, cx),
            _ => return false,
        }
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: Cmd) -> Option<bool> {
        Some(match cmd {
            Cmd::PlatMap | Cmd::PlatOverview | Cmd::PlatFind | Cmd::PlatTravel | Cmd::PlatBackpack => true,
            Cmd::PlatCleanup => true,
            // A selection or the item the character stands at.
            Cmd::PlatPickUp => self.can_pick_up(vcx),
            // The backpack is not empty.
            Cmd::PlatDrop(_) => self.carries(vcx) && vcx.core.place().kind().takes_items(),
            Cmd::PlatEmptyBackpack => self.carries(vcx),
            Cmd::PlatThrowAway => self.can_discard(vcx),
            _ => return None,
        })
    }
}

impl FileList {
    pub(crate) fn is_plat(&self) -> bool {
        self.core.mode() == ViewMode::Platformer
    }
}
