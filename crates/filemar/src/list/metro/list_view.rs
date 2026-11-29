//! The metro map behind [`ListView`]; when it is left, its tree scan keeps running and its map stays. The view paints
//! the map; the departures board beside it is the list's own rows, which the list paints after it.

use super::super::FileList;
use super::super::geom::{Rect, V2};
use super::super::view::{DragOver, FrameInfo, KeyUse, ListView, ViewTip};
use super::super::view_cx::{ViewMut, ViewRead};
use super::Metro;
use crate::commands::Cmd;
use crate::shared::Shared;
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

impl ListView for Metro {
    fn enter(&mut self, _: &mut ViewMut<'_>, _: ViewMode) {
        self.entered();
    }

    /// Paints the map beside the board's place and leaves what the board needs in the board.
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        b: Bounds<Pixels>,
        _: FrameInfo,
        h: Hitbox,
        w: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        let whole = Rect::from_bounds(b);
        let area = self.board.split(whole, Shared::get(cx).settings().metro_board_width);
        let frame = self.paint_map(vcx, (whole, area), &h, w, cx);
        self.board.set_frame(frame);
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

    /// The map's stations, unless the board has the keys.
    fn type_ahead(
        &mut self,
        vcx: &mut ViewMut<'_>,
        prefix: &str,
        skip_current: bool,
        cx: &mut Context<FileList>,
    ) -> bool {
        if self.board.has_keys() {
            return false;
        }
        self.type_ahead_to(vcx, prefix, skip_current, cx);
        true
    }

    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        self.board.row_at(vcx.core, p)
    }

    /// The map's stations take drops; the board's rows are the list's own.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[PathBuf], _: &mut Context<FileList>) -> DragOver {
        let before = self.drop_station();
        self.forget_drop();
        let target = match self.board.holds(p) {
            true => vcx
                .grid_drop_target(p, dragged, |vcx, p| vcx.core.viewport().grid_hit(p, vcx.core.shown().view().len())),
            false => self.drop_target(vcx, p, dragged),
        };
        DragOver { target, changed: self.drop_station() != before }
    }

    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut Context<FileList>) -> bool {
        self.forget_drop()
    }

    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        self.menu_anchor(vcx)
    }

    /// The top left corner of the map and the board together.
    fn origin(&self, _: &ViewRead<'_>) -> (f32, f32) {
        (self.board.whole().left(), self.board.whole().top())
    }

    /// The station under the pointer: its circle on screen and its node.
    fn tip(&self, _: &ViewRead<'_>) -> Option<ViewTip> {
        let (rect, node) = self.hover.tip()?;
        Some(ViewTip { rect, id: ("metro_tip", node as usize), text: SharedString::from(self.tip_text(node)) })
    }

    /// The map zooms around its middle.
    fn zoom(&mut self, _: &mut ViewMut<'_>, larger: bool, cx: &mut Context<FileList>) -> bool {
        self.zoom_step(larger, cx);
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, _: bool) -> Option<bool> {
        Some(true)
    }

    /// The FSN view's prune and unprune fold and unfold stations here.
    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: Cmd, cx: &mut Context<FileList>) -> bool {
        match cmd {
            Cmd::FsnPrune => self.fold(vcx, cx),
            Cmd::FsnUnprune => self.unfold(vcx, cx),
            Cmd::FsnMatch(forward) => self.go_to_match(vcx, forward, cx),
            _ => return false,
        }
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: Cmd) -> Option<bool> {
        Some(match cmd {
            // A station is unfolded.
            Cmd::FsnPrune => self.can_fold(),
            // A station to unfold leaves out subfolders.
            Cmd::FsnUnprune => self.can_unfold(vcx),
            Cmd::FsnMatch(_) => self.has_matches(vcx),
            _ => return None,
        })
    }
}

impl FileList {
    pub(in crate::list) fn is_metro(&self) -> bool {
        self.core.mode() == ViewMode::Metro
    }
}
