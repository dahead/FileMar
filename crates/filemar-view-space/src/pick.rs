//! What a node stands for and what is selected in a space view. A child of the focus (the tab's folder) is one of
//! the list's own items, selected as in every view, so every command works on it. Any deeper node is picked like the
//! landscape's scanned items: Open, Open in new tab, Open file location, Copy path, Copy name and dragging work on
//! it. A pick replaces the list's selection and the other way round. Also the tooltip of a node, where the context
//! menu opens from the keyboard, the rename field over a bar and the folder a drop goes into.

use super::NONE;
use super::Space;
use crate::theme as ts;
use filemar_fs::listing::{ItemIx, ItemKind, ItemVec};
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_fs::path::Place;
use filemar_fs::usage::{NodeKind, UsageTree};
use filemar_ui_base::format::{size_human, thousands};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::theme::metrics as m;
use filemar_view::built::{Built, ViewStamp};
use filemar_view::core::IndexStamp;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_parts::DropView;
use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::OsStr;

/// What the nodes stand for in the list: the list item of every node below the root of a flat tree (node `k`:
/// `flat[k - 1]`) and the items it was taken from (not built for a scanned tree), the list item of every node
/// (`None`: none) for the tree (counted by arrival), the focus and the list's items, and the picked nodes that are
/// not the list's own items.
#[derive(Default)]
pub(super) struct NodeItems {
    flat: Built<IndexStamp, Vec<ItemIx>>,
    items: Built<(u64, u32, ViewStamp), Vec<Option<ItemIx>>>,
    picked: Vec<u32>,
}

impl NodeItems {
    /// Whether the tree was taken from the list's items.
    pub(super) fn is_flat(&self) -> bool {
        self.flat.key().is_some()
    }

    /// The list item of each node below the root of a flat tree, while taken from the items as they are (`stamp`).
    pub(super) fn flat(&self, stamp: IndexStamp) -> Option<&Vec<ItemIx>> {
        self.flat.get(stamp)
    }

    pub(super) fn picked(&self) -> &[u32] {
        &self.picked
    }

    /// The nodes found again in a new tree are picked.
    pub(super) fn set_picked(&mut self, picked: Vec<u32>) {
        self.picked = picked;
    }

    pub(super) fn clear_picked(&mut self) {
        self.picked.clear();
    }

    /// A flat tree goes: what its nodes stood for goes with it.
    pub(super) fn forget(&mut self) {
        self.flat.forget();
        self.items.forget();
        self.picked.clear();
    }

    /// A new tree: its nodes' items are found again (`flat`: those of a flat tree and the items they were taken
    /// from).
    pub(super) fn new_tree(&mut self, flat: Option<(IndexStamp, Vec<ItemIx>)>) {
        self.items.forget();
        match flat {
            Some((stamp, flat)) => self.flat.set(stamp, flat),
            None => self.flat.forget(),
        }
    }
}

impl Space {
    /// Finds the list item of every child of the focus again after a new tree, focus or a change of the list.
    pub(super) fn sync_items(&mut self, vcx: &mut ViewMut<'_>) {
        let Some(items) = self.nodes.items.rebuild(self.items_key(&vcx.read())) else { return };
        items.clear();
        let Some(tree) = self.slot.get() else { return };
        items.resize(tree.nodes.len(), None);
        if self.nodes.flat.key().is_some() {
            // A flat tree knows its items: same names from different folders of search results stay apart. Those
            // of an older list stand for nothing now.
            let Some(flat) = self.nodes.flat.get(vcx.core.content().index_stamp()) else { return };
            let mut shown = ItemVec::filled(vcx.core.listing().len(), false);
            for &i in vcx.core.shown().view() {
                shown[i] = true;
            }
            for (k, &i) in flat.iter().enumerate() {
                if shown.get(i).copied().unwrap_or(false) && k + 1 < items.len() {
                    items[k + 1] = Some(i);
                }
            }
            return;
        }
        let children = &tree.nodes[self.framing.focus() as usize].children;
        let names: HashMap<&OsStr, u32> = children
            .iter()
            .filter(|&&c| tree.nodes[c as usize].kind != NodeKind::SmallerFiles)
            .map(|&c| (crate::model::os_name(tree, c), c))
            .collect();
        for &i in vcx.core.shown().view() {
            if let Some(&c) = names.get(vcx.core.listing().os_name(i)) {
                items[c as usize] = Some(i);
            }
        }
    }

    /// What the nodes' list items are found for: the tree, the focus and the list's items as they are now.
    fn items_key(&self, vcx: &ViewRead<'_>) -> (u64, u32, ViewStamp) {
        (self.slot.arrivals(), self.framing.focus(), vcx.core.view_stamp())
    }

    /// The list item of every node (`None`: none), while they were found for the tree, focus and list as they are
    /// now; `None` between a change and the next paint.
    pub(super) fn items_now(&self, vcx: &ViewRead<'_>) -> Option<&[Option<ItemIx>]> {
        self.nodes.items.get(self.items_key(vcx)).map(Vec::as_slice)
    }

    /// The list item `node` stands for.
    pub(super) fn item(&self, vcx: &ViewRead<'_>, node: u32) -> Option<ItemIx> {
        self.items_now(vcx)?.get(node as usize).copied().flatten()
    }

    /// The node of list item `item` (a child of the focus).
    fn node_of_item(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<u32> {
        let (tree, items) = (self.slot.get()?, self.items_now(vcx)?);
        tree.nodes[self.framing.focus() as usize]
            .children
            .iter()
            .copied()
            .find(|&c| items.get(c as usize) == Some(&Some(item)))
    }

    /// The keyboard focus follows the list's cursor where it moved without the view (type-ahead, select all).
    pub(super) fn follow_cursor(&mut self, vcx: &mut ViewMut<'_>) {
        if self.picks.follow(vcx.core.sel().cursor())
            && let Some(node) = vcx.core.sel().cursor().and_then(|i| self.node_of_item(&vcx.read(), i))
        {
            self.picks.set_cursor(Some(node));
        }
    }

    /// Whether `node` can be selected (a folder or a file, not the summed-up smaller files or a tail).
    pub(super) fn selectable(&self, node: u32) -> bool {
        let tree = self.slot.get();
        tree.is_some_and(|t| {
            node != NONE && t.nodes.get(node as usize).is_some_and(|n| n.kind != NodeKind::SmallerFiles)
        })
    }

    pub(super) fn is_folder(&self, node: u32) -> bool {
        let tree = self.slot.get();
        tree.is_some_and(|t| t.nodes.get(node as usize).is_some_and(|n| n.kind == NodeKind::Folder))
    }

    /// Whether `node` is selected (its list item, or picked).
    pub(super) fn selected(&self, vcx: &ViewRead<'_>, node: u32) -> bool {
        match self.item(vcx, node) {
            Some(item) => vcx.core.sel().is_selected(item),
            None => !vcx.core.has_selection() && self.nodes.picked.contains(&node),
        }
    }

    /// Selects `node` and puts the keyboard focus on it: alone, or (`toggle`, Ctrl) added or removed, or (`add`,
    /// Shift) added.
    pub(super) fn select(&mut self, vcx: &mut ViewMut<'_>, node: u32, toggle: bool, add: bool) {
        let Some(items) = self.items_now(&vcx.read()) else { return };
        let item = items.get(node as usize).copied().flatten();
        self.picks.set_cursor(Some(node));
        if let Some(item) = item {
            self.nodes.picked.clear();
            if toggle {
                vcx.core.sel_mut().toggle(item);
            } else if add {
                vcx.core.sel_mut().set(item, true);
                vcx.core.sel_mut().set_cursor(Some(item));
            } else {
                vcx.core.sel_mut().select_only(item);
            }
            self.picks.mark_seen(vcx.core.sel().cursor());
            return;
        }
        vcx.core.sel_mut().clear();
        let picked = &mut self.nodes.picked;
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

    /// Lets the list's selection and the picked nodes go.
    pub(super) fn clear_selection(&mut self, vcx: &mut ViewMut<'_>) {
        vcx.core.sel_mut().clear();
        self.nodes.picked.clear();
    }

    /// Whether nodes are picked (the caller checks that the list has no selection).
    pub(crate) fn has_picks(&self) -> bool {
        !self.nodes.picked.is_empty()
    }

    /// The picked nodes.
    pub(crate) fn picked_paths(&self, vcx: &ViewRead<'_>) -> Vec<Item> {
        let picked = self.nodes.picked.iter();
        let kind = |n| if self.is_folder(n) { ItemKind::Folder } else { ItemKind::File };
        picked.filter_map(|&n| Some(Item::new(self.path(vcx, n)?, kind(n)))).collect()
    }

    /// Esc: the picked nodes go; returns whether there were some.
    pub(super) fn drop_picks(&mut self) -> bool {
        let had = !self.nodes.picked.is_empty();
        self.nodes.picked.clear();
        had
    }

    /// Where the context menu opens from the keyboard: below the start of the focused (else a selected) node.
    pub(crate) fn menu_anchor(&self, vcx: &ViewRead<'_>) -> Option<gpui::Point<gpui::Pixels>> {
        let node =
            self.picks.cursor().or_else(|| self.map.hits().iter().map(|h| h.node).find(|&n| self.selected(vcx, n)))?;
        let r = self.rect_of(node)?.intersect(self.map.area());
        let at = v2(r.left() + ts::TEXT_PAD, r.bottom());
        self.map.area().contains(at).then(|| at.to_point())
    }

    /// Where the rename field of list item `item` goes: over its bar, at least [`ts::RENAME_MIN`] wide.
    pub(crate) fn field_rect(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Rect> {
        let r = self.rect_of(self.node_of_item(vcx, item)?)?.intersect(self.map.area());
        let h = m::LIST_ROW_HEIGHT - 4.0;
        let w = r.width().max(ts::RENAME_MIN).min(self.map.area().right() - r.left());
        Some(Rect::from_min_size(v2(r.left(), r.center().y - h / 2.0), v2(w, h)))
    }

    /// The tooltip of the hovered node: its name, size, share of its parent and of the focus, and a folder's file
    /// count; of a tail how many items it stands for and their size.
    pub(crate) fn tip_text(&self) -> String {
        let Some((_, (node, parent, tail))) = self.hover.tip() else { return String::new() };
        if node == NONE {
            return self.tail_text(parent, tail);
        }
        let Some(tree) = self.slot.get().filter(|t| (node as usize) < t.nodes.len()) else {
            return String::new();
        };
        let n = &tree.nodes[node as usize];
        let mut buf = String::new();
        let mut text = self.name(node).into_owned();
        size_human(n.size, &mut buf);
        text.push_str("  ·  ");
        text.push_str(&buf);
        let mut share = |of: u32| {
            let total = tree.nodes[of as usize].size;
            if of != node && total > 0 {
                let mut percent = String::new();
                filemar_ui_base::format::decimal(n.size as f64 * 100.0 / total as f64, 1, &mut percent);
                text.push_str("  ·  ");
                text.push_str(&filemar_i18n::tf!("space.share_of", percent, self.name(of)));
            }
        };
        if node != 0 && n.parent != self.framing.focus() {
            share(n.parent);
        }
        share(self.framing.focus());
        if n.kind == NodeKind::Folder {
            buf.clear();
            thousands(n.files, &mut buf);
            text.push_str("  ·  ");
            text.push_str(&filemar_i18n::tn!("space.files", n.files as usize, buf));
        }
        text
    }

    /// The tooltip of the tail of `parent`'s children from the `tail`-th on: "37 more items  ·  1.2 MB" and their
    /// files where they hold more.
    fn tail_text(&self, parent: u32, tail: u32) -> String {
        let Some(tree) = self.slot.get().filter(|t| (parent as usize) < t.nodes.len()) else {
            return String::new();
        };
        let rest = tree.nodes[parent as usize].children.get(tail as usize..).unwrap_or_default();
        let (size, files) = rest.iter().fold((0, 0), |(s, f), &c| {
            let n = &tree.nodes[c as usize];
            (s + n.size, f + n.files)
        });
        let mut buf = String::new();
        thousands(rest.len() as u64, &mut buf);
        let mut text = filemar_i18n::tn!("space.more_items", rest.len(), buf);
        buf.clear();
        size_human(size, &mut buf);
        text.push_str("  ·  ");
        text.push_str(&buf);
        if files > rest.len() as u64 {
            buf.clear();
            thousands(files, &mut buf);
            text.push_str("  ·  ");
            text.push_str(&filemar_i18n::tn!("space.files", files as usize, buf));
        }
        text
    }

    /// The name shown for `node`: the root's folder name, "123 smaller files", else its name.
    pub(super) fn name(&self, node: u32) -> Cow<'_, str> {
        match self.slot.get() {
            Some(tree) => node_name(tree, node),
            None => Cow::Borrowed(""),
        }
    }
}

/// The name shown for `node` of `tree`: the root's folder name, "123 smaller files", else its name.
pub(super) fn node_name(tree: &UsageTree, node: u32) -> Cow<'_, str> {
    let n = &tree.nodes[node as usize];
    match n.kind {
        NodeKind::SmallerFiles => {
            let mut count = String::new();
            thousands(n.files, &mut count);
            Cow::Owned(filemar_i18n::tf!("disk.smaller_files", count))
        }
        _ if node == 0 => tree.root.file_name().unwrap_or(tree.root.as_os_str()).to_string_lossy(),
        _ => Cow::Borrowed(&n.name),
    }
}

impl DropView for Space {
    type Key = u32;

    /// The folder a drop at `p` goes into: a folder bar's folder (not one being dragged), else the folder holding
    /// the file or the smaller files under the pointer, else the tab's folder.
    fn drop_target(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath]) -> Option<Place> {
        let hit = self.hit(p);
        let node = match hit {
            Some(h) if h.node != NONE && self.is_folder(h.node) => h.node,
            Some(h) if h.node != NONE => self.slot.get().map_or(NONE, |t| t.nodes[h.node as usize].parent),
            Some(h) => h.parent,
            None => self.framing.focus(),
        };
        let place = self.place(&vcx.read(), node).or_else(|| vcx.core.place().cloned())?;
        if filemar_view::view_parts::into_itself(&place, dragged) {
            return None;
        }
        self.drops.set_drop(Some(node));
        Some(place)
    }

    /// The drag left: no drop highlight; returns whether there was one.
    fn forget_drop(&mut self) -> bool {
        self.drops.take_drop()
    }

    fn drop_key(&self) -> Option<u32> {
        self.drops.drop()
    }
}
