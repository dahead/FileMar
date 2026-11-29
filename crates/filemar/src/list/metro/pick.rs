//! What a station stands for and what is selected on the metro map. A subfolder of the tab's folder is one of the
//! list's own items, selected as in every view, so every command works on it. Any other station is picked like the
//! FSN view's scanned items: Open, Open in new tab or window, Open file location and Copy path work on it. A pick
//! replaces the list's selection and the other way round. Also the tooltip of a station, and folding: "Show pruned
//! subfolders" unfolds the selected stations (without one selected, the top and "YOU") so they show all their
//! subfolders, and "Prune subfolders" folds the selected unfolded stations again (without one selected, all).

use super::super::FileList;
use super::super::built::{Built, ViewStamp};
use super::super::geom::V2;
use super::Metro;
use crate::format::{size_human, thousands};
use crate::list::view_cx::{ViewMut, ViewRead};
use filemar_fs::listing::ItemIx;
use filemar_scenes::scape::{NONE, Node, NodeKind};
use gpui::Context;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::PathBuf;

/// The picked stations' folders (tree nodes), and the list item of every station (`None`: not one of the list's
/// items) for the layout (counted) and the list's items.
#[derive(Default)]
pub(super) struct StationItems {
    picked: Vec<u32>,
    items: Built<(u64, ViewStamp), Vec<Option<ItemIx>>>,
}

impl StationItems {
    pub(super) fn clear_picked(&mut self) {
        self.picked.clear();
    }

    /// A new tree of the same anchor: the picks name its nodes (`node` maps an old one, gone ones to [`NONE`]).
    pub(super) fn remap_picked(&mut self, node: impl Fn(u32) -> u32) {
        self.picked.iter_mut().for_each(|n| *n = node(*n));
        self.picked.retain(|&n| n != NONE);
    }
}

impl Metro {
    /// Finds the list item of every station again after a new layout or a change of the list (only the stations
    /// below "YOU" can be one: the subfolders of the tab's folder).
    pub(super) fn sync_items(&mut self, vcx: &mut ViewMut<'_>) {
        let Some(items) = self.stations.items.rebuild((self.plan.layouts(), vcx.core.view_stamp())) else { return };
        items.clear();
        items.resize(self.plan.map().stations.len(), None);
        let (Some(here), Some(tree)) = (self.plan.here(), self.slot.get()) else { return };
        let below = self.plan.map().stations[here as usize].children();
        if below.is_empty() {
            return;
        }
        // A station whose folder the watcher removed has no node until the map is built again.
        let names: HashMap<&OsStr, u32> = below
            .filter(|&c| self.plan.map().stations[c as usize].node != NONE)
            .map(|c| (tree.os_name(self.plan.map().stations[c as usize].node), c))
            .collect();
        for &i in vcx.core.shown().view() {
            if vcx.core.listing().item(i).is_dir()
                && let Some(&c) = names.get(vcx.core.listing().os_name(i))
            {
                items[c as usize] = Some(i);
            }
        }
    }

    /// The list item of every station (`None`: none), while they were found for the layout and the list as they are
    /// now; `None` between a change and the next paint.
    fn items_now(&self, vcx: &ViewRead<'_>) -> Option<&[Option<ItemIx>]> {
        self.stations.items.get((self.plan.layouts(), vcx.core.view_stamp())).map(Vec::as_slice)
    }

    /// The list item station `s` stands for.
    fn item(&self, vcx: &ViewRead<'_>, s: u32) -> Option<ItemIx> {
        self.items_now(vcx)?.get(s as usize).copied().flatten()
    }

    /// Whether station `s` is selected (its list item, or picked).
    pub(super) fn selected(&self, vcx: &ViewRead<'_>, s: u32) -> bool {
        match self.item(vcx, s) {
            Some(item) => vcx.core.sel().is_selected(item),
            None => {
                !vcx.core.has_selection() && self.stations.picked.contains(&self.plan.map().stations[s as usize].node)
            }
        }
    }

    /// Selects station `s` and puts the focus on it: alone, or (`toggle`, Ctrl) added or removed, or (`add`, Shift)
    /// added.
    pub(super) fn select(&mut self, vcx: &mut ViewMut<'_>, s: u32, toggle: bool, add: bool) {
        let Some(items) = self.items_now(&vcx.read()) else { return };
        let item = items.get(s as usize).copied().flatten();
        let node = self.plan.map().stations[s as usize].node;
        self.picks.set_cursor(Some(node));
        if let Some(item) = item {
            self.stations.picked.clear();
            vcx.core.viewport_mut().scroll_mut().to_item = Some(item);
            if toggle {
                vcx.core.sel_mut().toggle(item);
            } else if add {
                vcx.core.sel_mut().set(item, true);
                vcx.core.sel_mut().set_cursor(Some(item));
            } else {
                vcx.core.sel_mut().select_only(item);
            }
            return;
        }
        vcx.core.sel_mut().clear();
        let picked = &mut self.stations.picked;
        match (toggle, add, picked.iter().position(|&n| n == node)) {
            (true, _, Some(pos)) => {
                picked.remove(pos);
            }
            (true, _, None) | (false, true, None) => picked.push(node),
            (false, true, Some(_)) => {}
            (false, false, _) => {
                picked.clear();
                picked.push(node);
            }
        }
    }

    /// Lets the list's selection and the picked stations go.
    pub(super) fn clear_selection(&mut self, vcx: &mut ViewMut<'_>) {
        vcx.core.sel_mut().clear();
        self.stations.picked.clear();
    }

    /// Whether stations are picked (the caller checks that the list has no selection).
    pub(in crate::list) fn has_picks(&self) -> bool {
        !self.stations.picked.is_empty()
    }

    /// The picked stations' folders.
    pub(in crate::list) fn picked_paths(&self) -> Vec<(PathBuf, bool)> {
        self.stations.picked.iter().filter_map(|&n| self.path(n)).map(|p| (p, true)).collect()
    }

    /// Esc: the picked stations go; returns whether there were some.
    pub(super) fn drop_picks(&mut self) -> bool {
        let had = !self.stations.picked.is_empty();
        self.stations.picked.clear();
        had
    }

    /// Where the context menu opens from the keyboard: below the focused (else the first selected) station.
    pub(in crate::list) fn menu_anchor(&self, vcx: &ViewRead<'_>) -> Option<gpui::Point<gpui::Pixels>> {
        let s = self
            .cursor_station()
            .or_else(|| (0..self.plan.map().stations.len() as u32).find(|&s| self.selected(vcx, s)))?;
        let p = self.station_screen(s);
        let at = super::super::geom::v2(p.x, p.y + self.station_radius(s));
        self.counts.area().contains(at).then(|| at.to_point())
    }

    /// The tooltip of the station of tree node `node`: its name, whether it is a link, without access or another file
    /// system, and of a read folder its entries, size and newest change.
    pub(in crate::list) fn tip_text(&self, node: u32) -> String {
        let Some(tree) = self.slot.get().filter(|t| (node as usize) < t.nodes().len()) else {
            return String::new();
        };
        let mut text = if node == 0 { self.top_name().to_owned() } else { tree.name(node).to_owned() };
        let n = tree.nodes()[node as usize];
        let states = [
            (Node::LINK, filemar_i18n::tr_mark!("metro.link")),
            (Node::DENIED, filemar_i18n::tr_mark!("metro.denied")),
            (Node::FOREIGN, filemar_i18n::tr_mark!("metro.foreign")),
        ];
        for (flag, id) in states {
            if n.flags & flag != 0 {
                text.push_str("  ·  ");
                text.push_str(filemar_i18n::t(id));
            }
        }
        if !self.slot.job().read_from_disk() || !matches!(n.kind, NodeKind::Folder { read: true }) {
            return text;
        }
        let mut buf = String::new();
        let mut add = |part: &str| {
            if !part.is_empty() {
                text.push_str("  ·  ");
                text.push_str(part);
            }
        };
        thousands(u64::from(n.entries), &mut buf);
        add(&filemar_i18n::tn!("common.items", n.entries as usize, buf));
        buf.clear();
        size_human(n.size, &mut buf);
        add(&buf);
        buf.clear();
        filemar_fs::listing::date_format().write(n.modified, filemar_fs::listing::unix_now(), &mut buf);
        add(&buf);
        text
    }

    /// The selected stations.
    fn selected_stations<'a>(&'a self, vcx: &'a ViewRead<'_>) -> impl Iterator<Item = u32> + 'a {
        (0..self.plan.map().stations.len() as u32).filter(|&s| self.selected(vcx, s))
    }

    /// The stations "Show pruned subfolders" unfolds: the selected ones leaving out subfolders, else the top and
    /// "YOU".
    fn unfold_targets(&self, vcx: &ViewRead<'_>) -> Vec<u32> {
        let stations = &self.plan.map().stations;
        let hiding = |&s: &u32| stations[s as usize].hidden > 0;
        let mut targets: Vec<u32> = self.selected_stations(vcx).filter(hiding).collect();
        if targets.is_empty() && self.selected_stations(vcx).next().is_none() {
            targets
                .extend([Some(0), self.plan.here()].into_iter().flatten().filter(|s| (*s as usize) < stations.len()));
            targets.retain(hiding);
        }
        targets
    }

    /// The folders "Prune subfolders" folds again: the selected unfolded ones, else all.
    fn fold_targets(&self, vcx: &ViewRead<'_>) -> Vec<u32> {
        let unfolded = self.plan.unfolded();
        let stations = &self.plan.map().stations;
        let mut nodes: Vec<u32> =
            self.selected_stations(vcx).map(|s| stations[s as usize].node).filter(|n| unfolded.contains(n)).collect();
        if nodes.is_empty() {
            nodes = unfolded.to_vec();
        }
        nodes
    }

    pub(in crate::list) fn can_unfold(&self, vcx: &ViewRead<'_>) -> bool {
        !self.unfold_targets(vcx).is_empty()
    }

    pub(in crate::list) fn can_fold(&self) -> bool {
        !self.plan.unfolded().is_empty()
    }

    /// Unfolds station `s` (a click on its "+n").
    pub(super) fn unfold_station(&mut self, s: u32) {
        let node = self.plan.map().stations[s as usize].node;
        self.plan.unfold(node);
    }

    /// "Show pruned subfolders" on the metro map.
    pub(in crate::list) fn unfold(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        for s in self.unfold_targets(&vcx.read()) {
            self.unfold_station(s);
        }
        cx.notify();
    }

    /// "Prune subfolders" on the metro map.
    pub(in crate::list) fn fold(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let nodes = self.fold_targets(&vcx.read());
        self.plan.fold(&nodes);
        cx.notify();
    }
}

impl Metro {
    /// A drag is over window point `p` outside the board's rows: a station's folder takes a drop (not a dragged one
    /// itself, nor one without access), the ground and the board's title the tab's folder.
    pub(in crate::list) fn drop_target(
        &mut self,
        vcx: &mut ViewMut<'_>,
        p: V2,
        dragged: &[PathBuf],
    ) -> Option<PathBuf> {
        if self.board.rect.is_some_and(|r| r.contains(p)) {
            return Some(vcx.core.folder().to_path_buf());
        }
        if !self.counts.area().contains(p) {
            return None;
        }
        let Some(s) = self.station_at(p) else { return Some(vcx.core.folder().to_path_buf()) };
        let node = self.plan.map().stations[s as usize].node;
        if self.flag(node, filemar_scenes::scape::Node::DENIED) {
            return None;
        }
        let path = self.path(node).filter(|path| !dragged.contains(path))?;
        self.drops.set_drop(Some(s));
        Some(path)
    }

    /// The station a drag is over.
    pub(in crate::list) fn drop_station(&self) -> Option<u32> {
        self.drops.drop()
    }

    /// The drag left the map: returns whether a station was its target.
    pub(in crate::list) fn forget_drop(&mut self) -> bool {
        self.drops.take_drop()
    }
}
