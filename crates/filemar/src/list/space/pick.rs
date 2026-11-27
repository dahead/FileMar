//! What a node stands for and what is selected in a space view. A child of the focus (the tab's folder) is one of
//! the list's own items, selected as in every view, so every command works on it. Any deeper node is picked like the
//! landscape's scanned items: Open, Open in new tab, Open file location, Copy path, Copy name and dragging work on
//! it. A pick replaces the list's selection and the other way round. Also the tooltip of a node, where the context
//! menu opens from the keyboard, the rename field over a bar and the folder a drop goes into.

use super::super::FileList;
use super::super::format::{size_human, thousands};
use super::super::geom::{Rect, V2, v2};
use super::NONE;
use crate::theme::{metrics as m, space as ts};
use filemar_core::disk_usage::{NodeKind, UsageTree};
use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::PathBuf;

impl FileList {
    /// Finds the list item of every child of the focus again after a new tree, focus or a change of the list.
    pub(super) fn space_sync_items(&mut self) {
        let sp = &*self.views.space;
        let key = (sp.trees, sp.focus, self.core.load_generation, self.core.content_version, self.core.view_version);
        if sp.items_key == Some(key) {
            return;
        }
        let sp = &mut *self.views.space;
        sp.items_key = Some(key);
        sp.items.clear();
        let Some(tree) = sp.tree.as_deref() else { return };
        sp.items.resize(tree.nodes.len(), NONE);
        if !sp.flat.is_empty() {
            // A flat tree knows its items: same names from different folders of search results stay apart.
            let mut shown = vec![false; self.core.listing.len()];
            for &i in &self.core.view {
                shown[i as usize] = true;
            }
            for (k, &i) in sp.flat.iter().enumerate() {
                if shown.get(i as usize).copied().unwrap_or(false) && k + 1 < sp.items.len() {
                    sp.items[k + 1] = i;
                }
            }
            return;
        }
        let children = &tree.nodes[sp.focus as usize].children;
        let names: HashMap<&OsStr, u32> = children
            .iter()
            .filter(|&&c| tree.nodes[c as usize].kind != NodeKind::SmallerFiles)
            .map(|&c| (filemar_core::space::os_name(tree, c), c))
            .collect();
        for &i in &self.core.view {
            if let Some(&c) = names.get(self.core.listing.os_name(i as usize)) {
                sp.items[c as usize] = i;
            }
        }
    }

    /// The list item `node` stands for.
    pub(super) fn space_item(&self, node: u32) -> Option<u32> {
        self.views.space.items.get(node as usize).copied().filter(|&i| i != NONE)
    }

    /// The node of list item `item` (a child of the focus).
    fn space_node_of_item(&self, item: u32) -> Option<u32> {
        let tree = self.views.space.tree.as_deref()?;
        tree.nodes[self.views.space.focus as usize].children.iter().copied().find(|&c| self.space_item(c) == Some(item))
    }

    /// The keyboard focus follows the list's cursor where it moved without the view (type-ahead, select all).
    pub(super) fn space_follow_cursor(&mut self) {
        if self.core.sel.cursor != self.views.space.seen_cursor {
            self.views.space.seen_cursor = self.core.sel.cursor;
            if let Some(node) = self.core.sel.cursor.and_then(|i| self.space_node_of_item(i)) {
                self.views.space.cursor = Some(node);
            }
        }
    }

    /// Whether `node` can be selected (a folder or a file, not the summed-up smaller files or a tail).
    pub(super) fn space_selectable(&self, node: u32) -> bool {
        let tree = self.views.space.tree.as_deref();
        tree.is_some_and(|t| {
            node != NONE && t.nodes.get(node as usize).is_some_and(|n| n.kind != NodeKind::SmallerFiles)
        })
    }

    pub(super) fn space_is_folder(&self, node: u32) -> bool {
        let tree = self.views.space.tree.as_deref();
        tree.is_some_and(|t| t.nodes.get(node as usize).is_some_and(|n| n.kind == NodeKind::Folder))
    }

    /// Whether `node` is selected (its list item, or picked).
    pub(super) fn space_selected(&self, node: u32) -> bool {
        match self.space_item(node) {
            Some(item) => self.core.sel.is_selected(item),
            None => !self.has_selection() && self.views.space.picked.contains(&node),
        }
    }

    /// Selects `node` and puts the keyboard focus on it: alone, or (`toggle`, Ctrl) added or removed, or (`add`,
    /// Shift) added.
    pub(super) fn space_select(&mut self, node: u32, toggle: bool, add: bool) {
        self.views.space.cursor = Some(node);
        if let Some(item) = self.space_item(node) {
            self.views.space.picked.clear();
            if toggle {
                self.core.sel.toggle(item);
            } else if add {
                self.core.sel.set(item, true);
                self.core.sel.cursor = Some(item);
            } else {
                self.core.sel.select_only(item);
            }
            self.views.space.seen_cursor = self.core.sel.cursor;
            return;
        }
        self.core.sel.clear();
        let picked = &mut self.views.space.picked;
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
    pub(super) fn space_clear_selection(&mut self) {
        self.core.sel.clear();
        self.views.space.picked.clear();
    }

    /// Whether nodes are picked (the caller checks that the list has no selection).
    pub(in crate::list) fn space_has_picks(&self) -> bool {
        !self.views.space.picked.is_empty()
    }

    /// The picked nodes: path and whether it is a folder.
    pub(in crate::list) fn space_picked_paths(&self) -> Vec<(PathBuf, bool)> {
        let picked = self.views.space.picked.iter();
        picked.filter_map(|&n| Some((self.space_path(n)?, self.space_is_folder(n)))).collect()
    }

    /// Esc: the picked nodes go; returns whether there were some.
    pub(super) fn space_drop_picks(&mut self) -> bool {
        let had = !self.views.space.picked.is_empty();
        self.views.space.picked.clear();
        had
    }

    /// Where the context menu opens from the keyboard: below the start of the focused (else a selected) node.
    pub(in crate::list) fn space_context_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let sp = &*self.views.space;
        let node = sp.cursor.or_else(|| sp.hits.iter().map(|h| h.node).find(|&n| self.space_selected(n)))?;
        let r = sp.rect_of(node)?.intersect(sp.area);
        let at = v2(r.left() + ts::TEXT_PAD, r.bottom());
        sp.area.contains(at).then(|| at.to_point())
    }

    /// Where the rename field of list item `item` goes: over its bar, at least [`ts::RENAME_MIN`] wide.
    pub(in crate::list) fn space_rename_rect(&self, item: u32) -> Option<Rect> {
        let r = self.views.space.rect_of(self.space_node_of_item(item)?)?.intersect(self.views.space.area);
        let h = m::LIST_ROW_HEIGHT - 4.0;
        let w = r.width().max(ts::RENAME_MIN).min(self.views.space.area.right() - r.left());
        Some(Rect::from_min_size(v2(r.left(), r.center().y - h / 2.0), v2(w, h)))
    }

    /// The tooltip of the hovered node: its name, size, share of its parent and of the focus, and a folder's file
    /// count; of a tail how many items it stands for and their size.
    pub(in crate::list) fn space_tip_text(&self) -> String {
        let Some((_, node, parent, tail)) = self.views.space.tip else { return String::new() };
        if node == NONE {
            return self.space_tail_text(parent, tail);
        }
        let Some(tree) = self.views.space.tree.as_deref().filter(|t| (node as usize) < t.nodes.len()) else {
            return String::new();
        };
        let n = &tree.nodes[node as usize];
        let mut buf = String::new();
        let mut text = self.space_name(node).into_owned();
        size_human(n.size, &mut buf);
        text.push_str("  ·  ");
        text.push_str(&buf);
        let mut share = |of: u32| {
            let total = tree.nodes[of as usize].size;
            if of != node && total > 0 {
                let mut percent = String::new();
                super::super::format::decimal(n.size as f64 * 100.0 / total as f64, 1, &mut percent);
                text.push_str("  ·  ");
                text.push_str(&filemar_core::tf!("space.share_of", percent, self.space_name(of)));
            }
        };
        if node != 0 && n.parent != self.views.space.focus {
            share(n.parent);
        }
        share(self.views.space.focus);
        if n.kind == NodeKind::Folder {
            buf.clear();
            thousands(n.files, &mut buf);
            text.push_str("  ·  ");
            text.push_str(&filemar_core::tn!("space.files", n.files as usize, buf));
        }
        text
    }

    /// The tooltip of the tail of `parent`'s children from the `tail`-th on: "37 more items  ·  1.2 MB" and their
    /// files where they hold more.
    fn space_tail_text(&self, parent: u32, tail: u32) -> String {
        let Some(tree) = self.views.space.tree.as_deref().filter(|t| (parent as usize) < t.nodes.len()) else {
            return String::new();
        };
        let rest = tree.nodes[parent as usize].children.get(tail as usize..).unwrap_or_default();
        let (size, files) = rest.iter().fold((0, 0), |(s, f), &c| {
            let n = &tree.nodes[c as usize];
            (s + n.size, f + n.files)
        });
        let mut buf = String::new();
        thousands(rest.len() as u64, &mut buf);
        let mut text = filemar_core::tn!("space.more_items", rest.len(), buf);
        buf.clear();
        size_human(size, &mut buf);
        text.push_str("  ·  ");
        text.push_str(&buf);
        if files > rest.len() as u64 {
            buf.clear();
            thousands(files, &mut buf);
            text.push_str("  ·  ");
            text.push_str(&filemar_core::tn!("space.files", files as usize, buf));
        }
        text
    }

    /// The name shown for `node`: the root's folder name, "123 smaller files", else its name.
    pub(super) fn space_name(&self, node: u32) -> Cow<'_, str> {
        match self.views.space.tree.as_deref() {
            Some(tree) => node_name(tree, node),
            None => Cow::Borrowed(""),
        }
    }

    /// The folder a drop at `p` goes into: a folder bar's folder (not one being dragged), else the folder holding
    /// the file or the smaller files under the pointer, else the tab's folder.
    pub(in crate::list) fn space_drop_target(&mut self, p: V2, dragged: &[PathBuf]) -> Option<PathBuf> {
        let hit = self.views.space.hit(p);
        let node = match hit {
            Some(h) if h.node != NONE && self.space_is_folder(h.node) => h.node,
            Some(h) if h.node != NONE => {
                self.views.space.tree.as_deref().map_or(NONE, |t| t.nodes[h.node as usize].parent)
            }
            Some(h) => h.parent,
            None => self.views.space.focus,
        };
        let path = self.space_path(node).unwrap_or_else(|| self.core.folder.clone());
        if dragged.contains(&path) {
            return None;
        }
        self.views.space.drop = Some(node);
        Some(path)
    }

    /// The drag left: no drop highlight; returns whether there was one.
    pub(in crate::list) fn space_forget_drop(&mut self) -> bool {
        self.views.space.drop.take().is_some()
    }

    pub(in crate::list) fn space_drop_node(&self) -> Option<u32> {
        self.views.space.drop
    }
}

/// The name shown for `node` of `tree`: the root's folder name, "123 smaller files", else its name.
pub(super) fn node_name(tree: &UsageTree, node: u32) -> Cow<'_, str> {
    let n = &tree.nodes[node as usize];
    match n.kind {
        NodeKind::SmallerFiles => {
            let mut count = String::new();
            thousands(n.files, &mut count);
            Cow::Owned(filemar_core::tf!("disk.smaller_files", count))
        }
        _ if node == 0 => tree.root.file_name().unwrap_or(tree.root.as_os_str()).to_string_lossy(),
        _ => Cow::Borrowed(&n.name),
    }
}
