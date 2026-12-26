//! The metro map behind [`ListView`]; when it is left, its tree scan keeps running and its map stays. The view paints
//! the map; the departures board beside it is the list's own rows, which the list paints after it.

use super::pick::DropTarget;
use super::{Metro, node_path};
use crate::model::StationId;
use filemar_core::settings::ModeId;
use filemar_core::zoom::ZoomChange;
use filemar_fs::listing::Row;
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::view_cmd::{SharedCmd, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange, RenameAt, TipId, ViewTip};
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
        self.board.set_whole(whole);
        let area = self.board.split(whole, self.prefs.board_width);
        let frame = self.paint_map(vcx, area, &h, w, cx);
        self.board.paint(vcx, frame, &h, w, cx);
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
            false => {
                let target = self.drop_target(vcx, p, dragged);
                self.drops.set_drop(target.as_ref().and_then(DropTarget::station));
                target.map(DropTarget::into_place)
            }
        };
        DragOver { target, changed: self.drops.drop() != before }
    }

    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut App) -> bool {
        self.drops.take_drop()
    }
}

impl ViewCommands for Metro {
    /// The map zooms around its middle, or lies as it did when it was first shown: fitted to the view.
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, change: ZoomChange, _: &mut App) -> bool {
        let (area, bounds) = (self.counts.area(), self.geo().bounds());
        match change {
            ZoomChange::Step(step) => self.camera.zoom_step(area, bounds, step),
            ZoomChange::Reset => self.camera.fit(area, bounds, self.plan.orientation()),
        }
        vcx.notify();
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, _: ZoomChange) -> Option<bool> {
        Some(true)
    }

    /// The FSN view's prune and unprune fold and unfold stations here, its next or previous match goes to a station.
    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: ViewCmd, _: &mut App) -> bool {
        let ViewCmd::Shared(cmd) = cmd else { return false };
        match cmd {
            SharedCmd::Prune => {
                let nodes = self.stations.fold_targets(&self.plan, vcx.core);
                self.plan.fold(&nodes);
            }
            SharedCmd::Unprune => {
                for s in self.stations.unfold_targets(&self.plan, vcx.core) {
                    if let Some(node) = self.plan.map()[s].node {
                        self.plan.unfold(node);
                    }
                }
            }
            SharedCmd::Match(step) => {
                // After the focused station (else "YOU", else the top): it is selected and scrolled into view.
                let current = self.plan.station(self.picks.cursor()).or(self.plan.here()).unwrap_or(StationId::TOP);
                if let Some(s) = self.search.next_match(self.plan.map(), current, step) {
                    self.board.focus = false;
                    self.key_go(vcx, s, Modifiers::none());
                }
                return true;
            }
        }
        vcx.notify();
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        Some(match cmd {
            // A station is unfolded.
            ViewCmd::Shared(SharedCmd::Prune) => !self.plan.unfolded().is_empty(),
            // A station to unfold leaves out subfolders.
            ViewCmd::Shared(SharedCmd::Unprune) => !self.stations.unfold_targets(&self.plan, vcx.core).is_empty(),
            ViewCmd::Shared(SharedCmd::Match(_)) => vcx.core.mode() == crate::MODE && self.search.has_matches(),
            // Its toggle (a setting, flipped by the window) applies while it is shown.
            ViewCmd::Own(_) => MetroCmd::of(cmd).map(|MetroCmd::Vertical| true)?,
        })
    }
}

/// The metro map's own commands (it answers the FSN view's prune, unprune and match, which that view declares).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MetroCmd {
    /// The vertical map (a setting the window flips).
    Vertical,
}

filemar_view::view_commands!(MetroCmd in crate::ID {
    [Vertical] = 0, "MetroVertical", filemar_i18n::tr_mark!("cmd.metro_vertical");
});

/// The metro map's own commands in View menu order.
pub(super) const COMMANDS: &[ViewCmdSpec] = &[MetroCmd::Vertical
    .spec()
    .toggles(filemar_view::setting_toggle!(super::PREFS, orientation is Orientation::Vertical))];

impl ViewLife for Metro {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = super::PREFS.get(vcx.host().view_sections(cx));
        self.states.settings_changed();
        vcx.notify();
    }

    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _cx: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => {
                if let Some(tree) = super::live::grafted(&self.slot, vcx, applied) {
                    self.swap_tree(tree, None);
                }
            }
            ListChange::FoldersChanged(_) | ListChange::Hidden => {}
        }
    }

    /// The view was switched to the metro map: the tab's folder becomes its top.
    fn enter(&mut self, _: &mut ViewMut<'_>, _: ModeId) {
        self.slot.forget_root();
        self.board.focus = false;
    }

    fn receive(&mut self, _: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        if let Ok(scan) = msg.downcast::<super::scan::Scanned>() {
            let super::scan::Scanned { run, anchor, tree, tags } = *scan;
            self.receive_tree(run, anchor, tree, tags);
        }
    }
}

impl ViewQueries for Metro {
    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<Row> {
        self.board.row_at(vcx.core, p)
    }

    /// Below the focused (else the first selected) station.
    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        let focused = self.plan.station(self.picks.cursor());
        let s = focused.or_else(|| self.stations.selected_stations(&self.plan, vcx.core).next())?;
        self.geo().below(s)
    }

    /// The top left corner of the map and the board together.
    fn origin(&self, _: &ViewRead<'_>) -> V2 {
        self.board.whole().min
    }

    /// The station under the pointer: its circle on screen and its node.
    fn tip(&self, _: &ViewRead<'_>) -> Option<ViewTip> {
        let (rect, node) = self.hover.tip()?;
        Some(ViewTip {
            rect,
            id: TipId::new(super::ID, node.index() as u64),
            text: SharedString::from(super::pick::tip_text(&self.slot, node)),
        })
    }

    /// The whole scene.
    fn chosen_rects(&self, _: &ViewRead<'_>) -> Vec<Rect> {
        vec![self.board.whole()]
    }
}

impl ViewRename for Metro {
    fn rename_at(&self, vcx: &ViewRead<'_>, item: filemar_fs::listing::ItemIx) -> RenameAt {
        RenameAt::in_view(self.board.rename_rect(vcx, item))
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
