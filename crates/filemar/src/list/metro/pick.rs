//! What a station stands for and what is selected on the metro map. A subfolder of the tab's folder is one of the
//! list's own items, selected as in every view, so every command works on it. Any other station is picked like the
//! FSN view's scanned items: Open, Open in new tab or window, Open file location and Copy path work on it. A pick
//! replaces the list's selection and the other way round. Also the tooltip of a station, and folding: "Show pruned
//! subfolders" unfolds the selected stations (without one selected, the top and "YOU") so they show all their
//! subfolders, and "Prune subfolders" folds the selected unfolded stations again (without one selected, all).

use super::super::FileList;
use super::super::format::{size_human, thousands};
use filemar_core::scape::scan::{NONE, NodeKind, flags};
use gpui::Context;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::PathBuf;

impl FileList {
    /// Finds the list item of every station again after a new layout or a change of the list (only the stations
    /// below "YOU" can be one: the subfolders of the tab's folder).
    pub(super) fn metro_sync_items(&mut self) {
        let key =
            (self.views.metro.layouts, self.core.load_generation, self.core.content_version, self.core.view_version);
        if self.views.metro.items_key == Some(key) {
            return;
        }
        let mt = &mut *self.views.metro;
        mt.items_key = Some(key);
        mt.items.clear();
        mt.items.resize(mt.map.stations.len(), NONE);
        let (Some(here), Some(tree)) = (mt.here, mt.tree.as_deref()) else { return };
        let below = mt.map.stations[here as usize].children();
        if below.is_empty() {
            return;
        }
        // A station whose folder the watcher removed has no node until the map is built again.
        let names: HashMap<&OsStr, u32> = below
            .filter(|&c| mt.map.stations[c as usize].node != NONE)
            .map(|c| (tree.os_name(mt.map.stations[c as usize].node), c))
            .collect();
        for &i in &self.core.view {
            if self.core.listing.item(i as usize).is_dir()
                && let Some(&c) = names.get(self.core.listing.os_name(i as usize))
            {
                mt.items[c as usize] = i;
            }
        }
    }

    /// The list item station `s` stands for.
    fn metro_item(&self, s: u32) -> Option<u32> {
        self.views.metro.items.get(s as usize).copied().filter(|&i| i != NONE)
    }

    /// Whether station `s` is selected (its list item, or picked).
    pub(super) fn metro_selected(&self, s: u32) -> bool {
        match self.metro_item(s) {
            Some(item) => self.core.sel.is_selected(item),
            None => {
                !self.has_selection()
                    && self.views.metro.picked.contains(&self.views.metro.map.stations[s as usize].node)
            }
        }
    }

    /// Selects station `s` and puts the focus on it: alone, or (`toggle`, Ctrl) added or removed, or (`add`, Shift)
    /// added.
    pub(super) fn metro_select(&mut self, s: u32, toggle: bool, add: bool) {
        let node = self.views.metro.map.stations[s as usize].node;
        self.views.metro.cursor = Some(node);
        if let Some(item) = self.metro_item(s) {
            self.views.metro.picked.clear();
            self.core.scroll.to_item = Some(item);
            if toggle {
                self.core.sel.toggle(item);
            } else if add {
                self.core.sel.set(item, true);
                self.core.sel.cursor = Some(item);
            } else {
                self.core.sel.select_only(item);
            }
            return;
        }
        self.core.sel.clear();
        let picked = &mut self.views.metro.picked;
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
    pub(super) fn metro_clear_selection(&mut self) {
        self.core.sel.clear();
        self.views.metro.picked.clear();
    }

    /// Whether stations are picked (the caller checks that the list has no selection).
    pub(in crate::list) fn metro_has_picks(&self) -> bool {
        !self.views.metro.picked.is_empty()
    }

    /// The picked stations' folders.
    pub(in crate::list) fn metro_picked_paths(&self) -> Vec<(PathBuf, bool)> {
        self.views.metro.picked.iter().filter_map(|&n| self.metro_path(n)).map(|p| (p, true)).collect()
    }

    /// Esc: the picked stations go; returns whether there were some.
    pub(super) fn metro_drop_picks(&mut self) -> bool {
        let had = !self.views.metro.picked.is_empty();
        self.views.metro.picked.clear();
        had
    }

    /// Where the context menu opens from the keyboard: below the focused (else the first selected) station.
    pub(in crate::list) fn metro_context_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let mt = &*self.views.metro;
        let s = mt.cursor_station().or_else(|| (0..mt.map.stations.len() as u32).find(|&s| self.metro_selected(s)))?;
        let p = mt.station_screen(s);
        let at = super::super::geom::v2(p.x, p.y + mt.station_radius(s));
        mt.area.contains(at).then(|| at.to_point())
    }

    /// The tooltip of the station of tree node `node`: its name, whether it is a link, without access or another file
    /// system, and of a read folder its entries, size and newest change.
    pub(in crate::list) fn metro_tip_text(&self, node: u32) -> String {
        let Some(tree) = self.views.metro.tree.as_deref().filter(|t| (node as usize) < t.nodes.len()) else {
            return String::new();
        };
        let mut text = if node == 0 { self.metro_top_name().to_owned() } else { tree.name(node).to_owned() };
        let n = tree.nodes[node as usize];
        let states = [
            (flags::LINK, filemar_core::tr_mark!("metro.link")),
            (flags::DENIED, filemar_core::tr_mark!("metro.denied")),
            (flags::FOREIGN, filemar_core::tr_mark!("metro.foreign")),
        ];
        for (flag, id) in states {
            if n.flags & flag != 0 {
                text.push_str("  ·  ");
                text.push_str(filemar_core::i18n::t(id));
            }
        }
        if !self.views.metro.scan.read_from_disk() || !matches!(n.kind, NodeKind::Folder { read: true }) {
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
        add(&filemar_core::tn!("common.items", n.entries as usize, buf));
        buf.clear();
        size_human(n.size, &mut buf);
        add(&buf);
        buf.clear();
        filemar_core::datetime::current().write(n.modified, filemar_core::datetime::now(), &mut buf);
        add(&buf);
        text
    }

    /// The selected stations.
    fn metro_selected_stations(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.views.metro.map.stations.len() as u32).filter(|&s| self.metro_selected(s))
    }

    /// The stations "Show pruned subfolders" unfolds: the selected ones leaving out subfolders, else the top and
    /// "YOU".
    fn metro_unfold_targets(&self) -> Vec<u32> {
        let stations = &self.views.metro.map.stations;
        let hiding = |&s: &u32| stations[s as usize].hidden > 0;
        let mut targets: Vec<u32> = self.metro_selected_stations().filter(hiding).collect();
        if targets.is_empty() && self.metro_selected_stations().next().is_none() {
            targets.extend(
                [Some(0), self.views.metro.here].into_iter().flatten().filter(|s| (*s as usize) < stations.len()),
            );
            targets.retain(hiding);
        }
        targets
    }

    /// The folders "Prune subfolders" folds again: the selected unfolded ones, else all.
    fn metro_fold_targets(&self) -> Vec<u32> {
        let unfolded = &self.views.metro.unfolded;
        let stations = &self.views.metro.map.stations;
        let mut nodes: Vec<u32> = self
            .metro_selected_stations()
            .map(|s| stations[s as usize].node)
            .filter(|n| unfolded.contains(n))
            .collect();
        if nodes.is_empty() {
            nodes.clone_from(unfolded);
        }
        nodes
    }

    pub(in crate::list) fn metro_can_unfold(&self) -> bool {
        !self.metro_unfold_targets().is_empty()
    }

    pub(in crate::list) fn metro_can_fold(&self) -> bool {
        !self.views.metro.unfolded.is_empty()
    }

    /// Unfolds station `s` (a click on its "+n").
    pub(super) fn metro_unfold_station(&mut self, s: u32) {
        let node = self.views.metro.map.stations[s as usize].node;
        if !self.views.metro.unfolded.contains(&node) {
            self.views.metro.unfolded.push(node);
            self.views.metro.folds += 1;
        }
    }

    /// "Show pruned subfolders" on the metro map.
    pub(in crate::list) fn metro_unfold(&mut self, cx: &mut Context<Self>) {
        for s in self.metro_unfold_targets() {
            self.metro_unfold_station(s);
        }
        cx.notify();
    }

    /// "Prune subfolders" on the metro map.
    pub(in crate::list) fn metro_fold(&mut self, cx: &mut Context<Self>) {
        let nodes = self.metro_fold_targets();
        self.views.metro.unfolded.retain(|n| !nodes.contains(n));
        self.views.metro.folds += 1;
        cx.notify();
    }
}
