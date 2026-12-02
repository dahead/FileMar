//! What a station stands for and what is selected on the metro map. A subfolder of the tab's folder is one of the
//! list's own items, selected as in every view, so every command works on it. Any other station is picked like the
//! FSN view's scanned items: Open, Open in new tab or window, Open file location and Copy path work on it. A pick
//! replaces the list's selection and the other way round. Also the tooltip of a station, and folding: "Show pruned
//! subfolders" unfolds the selected stations (without one selected, the top and "YOU") so they show all their
//! subfolders, and "Prune subfolders" folds the selected unfolded stations again (without one selected, all).

use super::plan::Plan;
use super::{Metro, Slot, node_path};
use filemar_fs::listing::ItemIx;
use filemar_scenes::scape::{NONE, Node, NodeKind, Tree};
use filemar_ui_base::format::{size_human, thousands};
use filemar_ui_base::geom::V2;
use filemar_view::built::{Built, ViewStamp};
use filemar_view::core::ListCore;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_parts::Picks;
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

    /// The picked stations' folders (tree nodes).
    pub(super) fn picked(&self) -> &[u32] {
        &self.picked
    }

    /// Esc: the picked stations go; returns whether there were some.
    pub(super) fn drop_picks(&mut self) -> bool {
        let had = !self.picked.is_empty();
        self.picked.clear();
        had
    }

    /// Finds the list item of every station of `plan` again after a new layout or a change of the list (only the
    /// stations below "YOU" can be one: the subfolders of the tab's folder; `tree`: the map's tree).
    pub(super) fn sync(&mut self, plan: &Plan, tree: Option<&Tree>, core: &ListCore) {
        let Some(items) = self.items.rebuild((plan.layouts(), core.view_stamp())) else { return };
        items.clear();
        items.resize(plan.map().stations.len(), None);
        let (Some(here), Some(tree)) = (plan.here(), tree) else { return };
        let stations = &plan.map().stations;
        let below = stations[here as usize].children();
        if below.is_empty() {
            return;
        }
        // A station whose folder the watcher removed has no node until the map is built again.
        let names: HashMap<&OsStr, u32> = below
            .filter(|&c| stations[c as usize].node != NONE)
            .map(|c| (tree.os_name(stations[c as usize].node), c))
            .collect();
        for &i in core.shown().view() {
            if core.listing().item(i).is_dir()
                && let Some(&c) = names.get(core.listing().os_name(i))
            {
                items[c as usize] = Some(i);
            }
        }
    }

    /// The list item of every station (`None`: none), while they were found for the layout and the list as they are
    /// now; `None` between a change and the next paint.
    fn items_now(&self, plan: &Plan, core: &ListCore) -> Option<&[Option<ItemIx>]> {
        self.items.get((plan.layouts(), core.view_stamp())).map(Vec::as_slice)
    }

    /// Whether station `s` is selected (its list item, or picked).
    pub(super) fn selected(&self, plan: &Plan, core: &ListCore, s: u32) -> bool {
        match self.items_now(plan, core).and_then(|items| items.get(s as usize).copied().flatten()) {
            Some(item) => core.sel().is_selected(item),
            None => !core.has_selection() && self.picked.contains(&plan.map().stations[s as usize].node),
        }
    }

    /// Selects station `s` and puts the focus (`picks`' cursor) on it: alone, or (`toggle`, Ctrl) added or removed,
    /// or (`add`, Shift) added.
    pub(super) fn select(
        &mut self,
        plan: &Plan,
        picks: &mut Picks<u32>,
        vcx: &mut ViewMut<'_>,
        (s, toggle, add): (u32, bool, bool),
    ) {
        let Some(items) = self.items_now(plan, vcx.core) else { return };
        let item = items.get(s as usize).copied().flatten();
        let node = plan.map().stations[s as usize].node;
        picks.set_cursor(Some(node));
        if let Some(item) = item {
            self.picked.clear();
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
        let picked = &mut self.picked;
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
        self.picked.clear();
    }

    /// The selected stations.
    pub(super) fn selected_stations<'a>(
        &'a self,
        plan: &'a Plan,
        core: &'a ListCore,
    ) -> impl Iterator<Item = u32> + 'a {
        (0..plan.map().stations.len() as u32).filter(move |&s| self.selected(plan, core, s))
    }

    /// The stations "Show pruned subfolders" unfolds: the selected ones leaving out subfolders, else the top and
    /// "YOU".
    pub(super) fn unfold_targets(&self, plan: &Plan, core: &ListCore) -> Vec<u32> {
        let stations = &plan.map().stations;
        let hiding = |&s: &u32| stations[s as usize].hidden > 0;
        let mut targets: Vec<u32> = self.selected_stations(plan, core).filter(hiding).collect();
        if targets.is_empty() && self.selected_stations(plan, core).next().is_none() {
            targets.extend([Some(0), plan.here()].into_iter().flatten().filter(|s| (*s as usize) < stations.len()));
            targets.retain(hiding);
        }
        targets
    }

    /// The folders "Prune subfolders" folds again: the selected unfolded ones, else all.
    pub(super) fn fold_targets(&self, plan: &Plan, core: &ListCore) -> Vec<u32> {
        let unfolded = plan.unfolded();
        let stations = &plan.map().stations;
        let mut nodes: Vec<u32> = self
            .selected_stations(plan, core)
            .map(|s| stations[s as usize].node)
            .filter(|n| unfolded.contains(n))
            .collect();
        if nodes.is_empty() {
            nodes = unfolded.to_vec();
        }
        nodes
    }
}

/// The tooltip of the station of tree node `node`: its name, whether it is a link, without access or another file
/// system, and of a read folder its entries, size and newest change.
pub(super) fn tip_text(slot: &Slot, node: u32) -> String {
    let Some(tree) = slot.get().filter(|t| (node as usize) < t.nodes().len()) else {
        return String::new();
    };
    let mut text = if node == 0 { super::top_name(slot).to_owned() } else { tree.name(node).to_owned() };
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
    if !super::scan::read_from_disk(slot.job()) || !matches!(n.kind, NodeKind::Folder { read: true }) {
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

impl Metro {
    /// A drag is over window point `p` outside the board's rows: a station's folder takes a drop (not a dragged one
    /// itself, nor one without access), the ground and the board's title the tab's folder.
    pub(crate) fn drop_target(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[PathBuf]) -> Option<PathBuf> {
        if self.board.rect.is_some_and(|r| r.contains(p)) {
            return Some(vcx.core.folder().to_path_buf());
        }
        if !self.counts.area().contains(p) {
            return None;
        }
        let Some(s) = self.geo().station_at(p) else { return Some(vcx.core.folder().to_path_buf()) };
        let node = self.plan.map().stations[s as usize].node;
        if super::states::flag(self.slot.get(), node, Node::DENIED) {
            return None;
        }
        let path = node_path(&self.slot, node).filter(|path| !dragged.contains(path))?;
        self.drops.set_drop(Some(s));
        Some(path)
    }
}
