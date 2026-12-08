//! What a station stands for and what is selected on the metro map. A subfolder of the tab's folder is one of the
//! list's own items, selected as in every view, so every command works on it. Any other station is picked like the
//! FSN view's scanned items: Open, Open in new tab or window, Open file location and Copy path work on it. A pick
//! replaces the list's selection and the other way round. Also the tooltip of a station, and folding: "Show pruned
//! subfolders" unfolds the selected stations (without one selected, the top and "YOU") so they show all their
//! subfolders, and "Prune subfolders" folds the selected unfolded stations again (without one selected, all).

use super::plan::Plan;
use super::{Metro, Slot, node_path};
use crate::model::{StationId, TOP_NODE};
use filemar_fs::listing::{ItemIx, SelectGesture};
use filemar_fs::path::ItemPath;
use filemar_fs::path::Place;
use filemar_fs::tree::{NodeFlag, NodeId, Tree};
use filemar_ui_base::format::{size_human, thousands};
use filemar_ui_base::geom::V2;
use filemar_view::built::{Built, ViewStamp};
use filemar_view::core::ListCore;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_parts::Picks;
use filemar_view::view_roles::TIP_SEPARATOR;
use std::collections::HashMap;
use std::ffi::OsStr;

/// What the stations' list items are found for: the layout (counted) and the list's items.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ItemsKey {
    layout: u64,
    list: ViewStamp,
}

impl ItemsKey {
    fn now(plan: &Plan, core: &ListCore) -> ItemsKey {
        ItemsKey { layout: plan.layouts(), list: core.view_stamp() }
    }
}

/// What a drop on the map goes into.
pub(crate) enum DropTarget {
    /// The folder of a station.
    Station { station: StationId, place: Place },
    /// The tab's folder: the free ground, or the board's title.
    TabFolder(Place),
}

impl DropTarget {
    /// The station that lights up for it.
    pub(crate) fn station(&self) -> Option<StationId> {
        match self {
            DropTarget::Station { station, .. } => Some(*station),
            DropTarget::TabFolder(_) => None,
        }
    }

    pub(crate) fn into_place(self) -> Place {
        match self {
            DropTarget::Station { place, .. } | DropTarget::TabFolder(place) => place,
        }
    }
}

/// The picked stations' folders (tree nodes), and the list item of every station (`None`: not one of the list's
/// items).
#[derive(Default)]
pub(super) struct StationItems {
    picked: Vec<NodeId>,
    items: Built<ItemsKey, Vec<Option<ItemIx>>>,
}

impl StationItems {
    pub(super) fn clear_picked(&mut self) {
        self.picked.clear();
    }

    /// A new tree of the same anchor: the picks name its nodes (`node` maps an old one, gone ones to `None`).
    pub(super) fn remap_picked(&mut self, node: impl Fn(NodeId) -> Option<NodeId>) {
        self.picked = self.picked.iter().filter_map(|&n| node(n)).collect();
    }

    /// The picked stations' folders (tree nodes).
    pub(super) fn picked(&self) -> &[NodeId] {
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
        let Some(items) = self.items.rebuild(ItemsKey::now(plan, core)) else { return };
        items.clear();
        items.resize(plan.map().stations.len(), None);
        let (Some(here), Some(tree)) = (plan.here(), tree) else { return };
        let map = plan.map();
        let below = map[here].children;
        if below.is_empty() {
            return;
        }
        // A station whose folder the watcher removed has no node until the map is built again.
        let names: HashMap<&OsStr, StationId> = below.filter_map(|c| Some((tree.os_name(map[c].node?), c))).collect();
        for &i in core.shown().view() {
            if core.listing().item(i).is_dir()
                && let Some(&c) = names.get(core.listing().os_name(i))
            {
                items[c.index()] = Some(i);
            }
        }
    }

    /// The list item of every station (`None`: none), while they were found for the layout and the list as they are
    /// now; `None` between a change and the next paint.
    fn items_now(&self, plan: &Plan, core: &ListCore) -> Option<&[Option<ItemIx>]> {
        self.items.get(ItemsKey::now(plan, core)).map(Vec::as_slice)
    }

    /// Whether station `s` is selected (its list item, or picked).
    pub(super) fn selected(&self, plan: &Plan, core: &ListCore, s: StationId) -> bool {
        match self.items_now(plan, core).and_then(|items| items.get(s.index()).copied().flatten()) {
            Some(item) => core.sel().is_selected(item),
            None => !core.has_selection() && plan.map()[s].node.is_some_and(|n| self.picked.contains(&n)),
        }
    }

    /// Selects station `s` by `gesture` and puts the focus (`picks`' cursor) on it.
    pub(super) fn select(
        &mut self,
        plan: &Plan,
        picks: &mut Picks<NodeId>,
        vcx: &mut ViewMut<'_>,
        s: StationId,
        gesture: SelectGesture,
    ) {
        let Some(items) = self.items_now(plan, vcx.core) else { return };
        let item = items.get(s.index()).copied().flatten();
        let Some(node) = plan.map()[s].node else { return };
        picks.set_cursor(Some(node));
        if let Some(item) = item {
            self.picked.clear();
            vcx.core.viewport_mut().scroll_mut().to_item = Some(item);
            vcx.core.sel_mut().pick(item, gesture);
            return;
        }
        vcx.core.sel_mut().clear();
        let picked = &mut self.picked;
        match (gesture, picked.iter().position(|&n| n == node)) {
            (SelectGesture::Toggle, Some(pos)) => {
                picked.remove(pos);
            }
            (SelectGesture::Toggle | SelectGesture::Add, None) => picked.push(node),
            (SelectGesture::Add, Some(_)) => {}
            (SelectGesture::Only, _) => {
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
    ) -> impl Iterator<Item = StationId> + 'a {
        plan.map().ids().filter(move |&s| self.selected(plan, core, s))
    }

    /// The stations "Show pruned subfolders" unfolds: the selected ones leaving out subfolders, else the top and
    /// "YOU".
    pub(super) fn unfold_targets(&self, plan: &Plan, core: &ListCore) -> Vec<StationId> {
        let map = plan.map();
        let hiding = |&s: &StationId| map.get(s).is_some_and(|st| st.hidden > 0);
        let mut targets: Vec<StationId> = self.selected_stations(plan, core).filter(hiding).collect();
        if targets.is_empty() && self.selected_stations(plan, core).next().is_none() {
            targets.extend([Some(StationId::TOP), plan.here()].into_iter().flatten().filter(hiding));
        }
        targets
    }

    /// The folders "Prune subfolders" folds again: the selected unfolded ones, else all.
    pub(super) fn fold_targets(&self, plan: &Plan, core: &ListCore) -> Vec<NodeId> {
        let unfolded = plan.unfolded();
        let map = plan.map();
        let mut nodes: Vec<NodeId> =
            self.selected_stations(plan, core).filter_map(|s| map[s].node).filter(|n| unfolded.contains(n)).collect();
        if nodes.is_empty() {
            nodes = unfolded.to_vec();
        }
        nodes
    }
}

/// The tooltip of the station of tree node `node`: its name, whether it is a link, without access or another file
/// system, and of a read folder its entries, size and newest change.
pub(super) fn tip_text(slot: &Slot, node: NodeId) -> String {
    let Some(tree) = slot.get().filter(|t| node.index() < t.nodes().len()) else {
        return String::new();
    };
    let name = if node == TOP_NODE { super::top_name(slot).unwrap_or_default() } else { tree.name(node) };
    let mut text = name.to_owned();
    let n = &tree[node];
    let states = [
        (NodeFlag::Link, filemar_i18n::tr_mark!("metro.link")),
        (NodeFlag::Denied, filemar_i18n::tr_mark!("metro.denied")),
        (NodeFlag::Foreign, filemar_i18n::tr_mark!("metro.foreign")),
    ];
    for (flag, id) in states {
        if n.flags.has(flag) {
            text.push_str(TIP_SEPARATOR);
            text.push_str(filemar_i18n::t(id));
        }
    }
    let Some(contents) = n.contents().filter(|_| super::scan::read_from_disk(slot.job())) else {
        return text;
    };
    let mut buf = String::new();
    let mut add = |part: &str| {
        if !part.is_empty() {
            text.push_str(TIP_SEPARATOR);
            text.push_str(part);
        }
    };
    thousands(u64::from(contents.entries), &mut buf);
    add(&filemar_i18n::tn!("common.items", contents.entries as usize, buf));
    buf.clear();
    size_human(n.size, &mut buf);
    add(&buf);
    buf.clear();
    filemar_ui_base::format::date(n.modified, &mut buf);
    add(&buf);
    text
}

impl Metro {
    /// What a drag over window point `p` outside the board's rows would drop into: a station's folder (not a dragged
    /// one itself, nor one without access), on the ground and the board's title the tab's folder.
    pub(crate) fn drop_target(&self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath]) -> Option<DropTarget> {
        let tab_folder = |vcx: &ViewMut<'_>| vcx.core.place().cloned().map(DropTarget::TabFolder);
        if self.board.rect.is_some_and(|r| r.contains(p)) {
            return tab_folder(vcx);
        }
        if !self.counts.area().contains(p) {
            return None;
        }
        let Some(station) = self.geo().station_at(p) else { return tab_folder(vcx) };
        let node = self.plan.map()[station].node?;
        if super::states::flag(self.slot.get(), node, NodeFlag::Denied) {
            return None;
        }
        let place = node_path(&self.slot, node).and_then(|path| vcx.place_at(&path))?;
        if filemar_view::view_parts::into_itself(&place, dragged, vcx.host().path_case()) {
            return None;
        }
        Some(DropTarget::Station { station, place })
    }
}
