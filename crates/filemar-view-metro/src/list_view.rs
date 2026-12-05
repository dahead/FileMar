//! The metro map behind [`ListView`]; when it is left, its tree scan keeps running and its map stays. The view paints
//! the map; the departures board beside it is the list's own rows, which the list paints after it.

use super::{Metro, node_path};
use filemar_core::settings::ModeId;
use filemar_core::zoom::ZoomStep;
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::view_cmd::{ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange, ViewTip};
use filemar_view::view_roles::{
    ItemTargets, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries, ViewRename,
};
use gpui::App;
use gpui::Modifiers;
use gpui::{Bounds, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};

impl ViewPaint for Metro {
    /// Paints the map beside the board's place and leaves what the board needs in the board.
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        b: Bounds<Pixels>,
        _: FrameInfo,
        h: Hitbox,
        w: &mut Window,
        cx: &mut App,
    ) {
        let whole = Rect::from_bounds(b);
        let area = self.board.split(whole, super::PREFS.get(&vcx.host().settings(cx).views).board_width);
        let frame = self.paint_map(vcx, (whole, area), &h, w, cx);
        let tip = self.hover.tip().map(|t| t.1);
        self.board.paint(vcx, (frame, tip), &h, w, cx);
    }
}

impl ViewKeys for Metro {
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        if self.key_pressed(vcx, &e.keystroke) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    /// The map's stations, unless the board has the keys.
    fn type_ahead(&mut self, vcx: &mut ViewMut<'_>, prefix: &str, skip_current: bool, _: &mut App) -> bool {
        if self.board.has_keys() {
            return false;
        }
        self.type_ahead_to(vcx, prefix, skip_current);
        true
    }
}

impl ViewDrop for Metro {
    /// The map's stations take drops; the board's rows are the list's own.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath], _: &mut App) -> DragOver {
        let before = self.drops.drop();
        self.drops.take_drop();
        let target = match self.board.holds(p) {
            true => vcx
                .grid_drop_target(p, dragged, |vcx, p| vcx.core.viewport().grid_hit(p, vcx.core.shown().view().len())),
            false => self.drop_target(vcx, p, dragged),
        };
        DragOver { target, changed: self.drops.drop() != before }
    }

    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut App) -> bool {
        self.drops.take_drop()
    }
}

impl ViewCommands for Metro {
    /// The map zooms around its middle.
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, step: ZoomStep, _: &mut App) -> bool {
        let bounds = self.geo().bounds();
        self.camera.zoom_step(self.counts.area(), bounds, step);
        vcx.notify();
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, _: ZoomStep) -> Option<bool> {
        Some(true)
    }

    /// The FSN view's prune and unprune fold and unfold stations here.
    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: ViewCmd, _: &mut App) -> bool {
        match cmd {
            PRUNE => {
                let nodes = self.stations.fold_targets(&self.plan, vcx.core);
                self.plan.fold(&nodes);
            }
            UNPRUNE => {
                for s in self.stations.unfold_targets(&self.plan, vcx.core) {
                    self.plan.unfold(self.plan.map().stations[s as usize].node);
                }
            }
            c if c.is(MATCH) => {
                // After the focused station (else "YOU", else the top): it is selected and scrolled into view.
                let current = self.plan.station(self.picks.cursor()).or(self.plan.here()).unwrap_or(0);
                let stations = self.plan.map().stations.len();
                if let Some(s) = self.search.next_match(stations, current, c.step()) {
                    self.board.focus = false;
                    self.key_go(vcx, s, Modifiers::none());
                }
                return true;
            }
            _ => return false,
        }
        vcx.notify();
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        Some(match cmd {
            // A station is unfolded.
            PRUNE => !self.plan.unfolded().is_empty(),
            // A station to unfold leaves out subfolders.
            UNPRUNE => !self.stations.unfold_targets(&self.plan, vcx.core).is_empty(),
            c if c.is(MATCH) => vcx.core.mode() == crate::MODE && self.search.has_matches(),
            // Its toggle (a setting, flipped by the window) applies while it is shown.
            VERTICAL => true,
            _ => return None,
        })
    }
}

/// The FSN view's prune and unprune, and its next or previous match (made by `ViewCmd::toward`), which metro answers
/// too.
const PRUNE: ViewCmd = ViewCmd::new("fsn_prune");
const UNPRUNE: ViewCmd = ViewCmd::new("fsn_unprune");
const MATCH: ViewCmd = ViewCmd::new("fsn_match");
/// The vertical map (a setting the window flips).
const VERTICAL: ViewCmd = ViewCmd::new("metro_vertical");

/// The metro map's own commands (it answers the FSN view's prune, unprune and match, which that view declares).
pub(super) const COMMANDS: &[ViewCmdSpec] =
    &[ViewCmdSpec::new(VERTICAL, "MetroVertical", filemar_i18n::tr_mark!("cmd.metro_vertical"))
        .toggles(filemar_view::setting_toggle!(super::PREFS, orientation is Orientation::Vertical))];

impl ViewLife for Metro {
    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _cx: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => {
                if let Some(tree) = super::live::grafted(&self.slot, vcx, applied) {
                    self.swap_tree(tree, None);
                }
            }
            ListChange::FoldersChanged(_) => {}
        }
    }

    /// The view was switched to the metro map: the tab's folder becomes its top.
    fn enter(&mut self, _: &mut ViewMut<'_>, _: ModeId) {
        self.slot.forget_root();
        self.board.focus = false;
    }

    fn receive(&mut self, _: &mut ViewMut<'_>, run: u64, msg: ViewMsg, _: &mut App) {
        if let Ok(scan) = msg.downcast::<super::scan::Scanned>() {
            let super::scan::Scanned { anchor, tree, tags } = *scan;
            self.receive_tree(run, anchor, tree, tags);
        }
    }
}

impl ViewQueries for Metro {
    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        self.board.row_at(vcx.core, p)
    }

    /// Below the focused (else the first selected) station.
    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        let focused = self.plan.station(self.picks.cursor());
        let s = focused.or_else(|| self.stations.selected_stations(&self.plan, vcx.core).next())?;
        self.geo().below(s)
    }

    /// The top left corner of the map and the board together.
    fn origin(&self, _: &ViewRead<'_>) -> (f32, f32) {
        (self.board.whole().left(), self.board.whole().top())
    }

    /// The station under the pointer: its circle on screen and its node.
    fn tip(&self, _: &ViewRead<'_>) -> Option<ViewTip> {
        let (rect, node) = self.hover.tip()?;
        Some(ViewTip {
            rect,
            id: ("metro_tip", node as usize),
            text: SharedString::from(super::pick::tip_text(&self.slot, node)),
        })
    }
}

impl ViewRename for Metro {
    fn rename_rect(
        &self,
        vcx: &ViewRead<'_>,
        item: filemar_fs::listing::ItemIx,
    ) -> Option<Option<filemar_ui_base::geom::Rect>> {
        Some(self.board.rename_rect(vcx, item))
    }
}

impl ItemTargets for Metro {
    fn picks(&self) -> bool {
        !self.stations.picked().is_empty()
    }

    fn picked(&self, _: &ViewRead<'_>) -> Vec<Item> {
        self.stations.picked().iter().filter_map(|&n| node_path(&self.slot, n)).map(Item::folder).collect()
    }
}
