//! What the metro map shows of its stations beyond the tree's shape, worked out once per change of its source, never
//! per frame: the cut folders (the clipboard's cut mark), each folder's color (its own or its nearest colored
//! ancestor's, which its line takes), the tags the tag index knows (read with the scan), and the search: the text
//! type-ahead collects while it is typed, else the filter's, matched against the scan's lowercase names
//! (type-ahead: names starting with it, the filter: names containing it or matching its wildcards). The search moves
//! nothing: a station that neither matches nor leads to a match fades and loses its name, a matching one gets the
//! accent ring, and next and previous match (Ctrl+G, Ctrl+Shift+G) go through the matching stations in the map's
//! order (down each line before the next one).

use super::super::FileList;
use super::super::scape::NodeTags;
use crate::ops::clip::CutMark;
use crate::shared::Shared;
use filemar_core::folder_colors::Rgb;
use filemar_core::listing::filter::TextFilter;
use filemar_core::scape::scan::{NONE, flags};
use filemar_core::tags::{self, TagMask};
use gpui::{Context, Modifiers};
use std::collections::{HashMap, HashSet};

/// A node matches the search, or one below it does.
const MATCHES: u8 = 2;
const LEADS: u8 = 1;

#[derive(Default)]
pub(super) struct States {
    /// Cut folders (nodes), and the (cut version, trees) they were found for.
    cut: HashSet<u32>,
    cut_key: Option<(u64, u64)>,
    /// Each node's folder color (empty without colors), and the (colors version, trees) they follow.
    colors: Vec<Option<Rgb>>,
    colors_key: Option<(u64, u64)>,
    /// Stored tag values of nodes and a counter of their changes; their tag masks (only nonzero ones) and the
    /// (settings version, values version) those follow.
    tag_values: NodeTags,
    values_version: u64,
    masks: HashMap<u32, TagMask>,
    masks_key: Option<(u64, u64)>,
}

#[derive(Default)]
pub(super) struct Search {
    /// What the marks were found for: the text, whether it is a prefix, the trees and the layouts.
    text: String,
    prefix: bool,
    key: Option<(u64, u64)>,
    /// Per node: [`MATCHES`] and [`LEADS`] bits (empty: no search).
    marks: Vec<u8>,
    /// The matching stations in the map's order, and each station's place in that order.
    stations: Vec<u32>,
    rank: Vec<u32>,
}

impl FileList {
    /// Brings the cut folders, the folder colors, the tag masks and the search's marks up to date (only what
    /// changed).
    pub(super) fn metro_sync_states(&mut self, cx: &gpui::App) {
        let (shared, mt) = (Shared::get(cx), &mut *self.views.metro);
        let (Some(anchor), Some(tree), trees) = (mt.anchor.as_deref(), mt.tree.as_deref(), mt.trees) else { return };
        let s = &mut mt.states;
        let cut = cx.try_global::<CutMark>();
        let key = (cut.map_or(0, |c| c.version), trees);
        if s.cut_key != Some(key) {
            s.cut_key = Some(key);
            s.cut.clear();
            if let Some(cut) = cut
                && let Some(folder) = Self::metro_node_of(tree, anchor, &cut.folder)
            {
                s.cut.extend(tree.children(folder).filter(|&c| cut.names.contains(tree.name(c))));
            }
        }
        let colors = &shared.settings.folder_colors;
        let key = (colors.version(), trees);
        if s.colors_key != Some(key) {
            s.colors_key = Some(key);
            s.colors.clear();
            if !colors.is_empty() {
                // A parent always comes before its children, so its path and color are there when they come.
                let mut paths: Vec<std::path::PathBuf> = Vec::with_capacity(tree.nodes.len());
                for (i, n) in tree.nodes.iter().enumerate() {
                    let (path, parent) = match n.parent {
                        NONE => (anchor.to_path_buf(), colors.inherited(anchor)),
                        p => (paths[p as usize].join(tree.os_name(i as u32)), s.colors[p as usize]),
                    };
                    s.colors.push(if n.parent == NONE { parent } else { colors.get(&path).or(parent) });
                    paths.push(path);
                }
            }
        }
        let key = (shared.settings_version, s.values_version);
        if s.masks_key != Some(key) {
            s.masks_key = Some(key);
            let list = shared.settings.tags.as_deref().unwrap_or_default();
            let masks = s.tag_values.iter().map(|(n, value)| (*n, tags::mask(list, value)));
            s.masks = masks.filter(|(_, mask)| *mask != 0).collect();
        }
        self.metro_sync_search();
    }

    /// Finds the search's matches again when its text, the tree or the layout changed.
    fn metro_sync_search(&mut self) {
        let key = Some((self.views.metro.trees, self.views.metro.layouts));
        let query = self.scape_beam_query();
        let sr = &self.views.metro.search;
        let same = match query {
            Some((text, prefix)) => sr.key == key && sr.prefix == prefix && sr.text == text,
            None => sr.text.is_empty(),
        };
        if same {
            return;
        }
        let query = query.map(|(text, prefix)| (text.to_owned(), prefix));
        let mut sr = std::mem::take(&mut self.views.metro.search);
        (sr.key, sr.prefix) = (key, query.as_ref().is_some_and(|q| q.1));
        sr.text.clear();
        sr.marks.clear();
        sr.stations.clear();
        if let (Some((text, prefix)), Some(tree)) = (query, self.views.metro.tree.as_deref()) {
            sr.text.push_str(&text);
            let filter = if prefix { None } else { TextFilter::new(&text) };
            let matches = |lower: &str| {
                if prefix {
                    lower.starts_with(text.as_str())
                } else {
                    filter.as_ref().is_some_and(|f| f.matches(lower))
                }
            };
            sr.marks.resize(tree.nodes.len(), 0);
            // Children come after their parents: one pass from the end carries "leads to a match" up.
            for i in (1..tree.nodes.len()).rev() {
                if matches(tree.lower(i as u32)) {
                    sr.marks[i] |= MATCHES | LEADS;
                }
                let parent = tree.nodes[i].parent;
                if sr.marks[i] != 0 && parent != NONE {
                    sr.marks[parent as usize] |= LEADS;
                }
            }
            self.metro_rank_matches(&mut sr);
        }
        self.views.metro.search = sr;
    }

    /// The matching stations in the map's order: depth first from the top, children in their order.
    fn metro_rank_matches(&self, sr: &mut Search) {
        let stations = &self.views.metro.map.stations;
        sr.rank.clear();
        sr.rank.resize(stations.len(), 0);
        let mut stack = vec![0u32];
        let mut next = 0;
        while let Some(s) = stack.pop() {
            let Some(st) = stations.get(s as usize) else { continue };
            sr.rank[s as usize] = next;
            next += 1;
            if sr.marks.get(st.node as usize).is_some_and(|&m| m & MATCHES != 0) {
                sr.stations.push(s);
            }
            stack.extend(st.children().rev());
        }
    }

    /// Whether node `node` is cut.
    pub(super) fn metro_cut(&self, node: u32) -> bool {
        !self.views.metro.states.cut.is_empty() && self.views.metro.states.cut.contains(&node)
    }

    /// The color the user gave the folder of node `node` (or its nearest colored ancestor).
    pub(super) fn metro_color(&self, node: u32) -> Option<Rgb> {
        self.views.metro.states.colors.get(node as usize).copied().flatten()
    }

    /// The tags of node `node`, as bits by tag list position.
    pub(super) fn metro_tags(&self, node: u32) -> TagMask {
        let masks = &self.views.metro.states.masks;
        if masks.is_empty() { 0 } else { masks.get(&node).copied().unwrap_or(0) }
    }

    /// The stored tag values of the nodes.
    pub(super) fn metro_node_tags(&self) -> &NodeTags {
        &self.views.metro.states.tag_values
    }

    /// The tags of a new tree's nodes.
    pub(super) fn metro_set_node_tags(&mut self, tags: NodeTags) {
        let s = &mut self.views.metro.states;
        if !(tags.is_empty() && s.tag_values.is_empty()) {
            s.tag_values = tags;
            s.values_version += 1;
        }
    }

    /// Whether node `node` carries the scan's flag `flag`.
    pub(super) fn metro_flag(&self, node: u32, flag: u8) -> bool {
        let tree = self.views.metro.tree.as_deref();
        tree.and_then(|t| t.nodes.get(node as usize)).is_some_and(|n| n.flags & flag != 0)
    }

    /// Whether node `node` is hidden.
    pub(super) fn metro_hidden(&self, node: u32) -> bool {
        self.metro_flag(node, flags::HIDDEN)
    }

    /// The search leaves node `node` out: it neither matches nor leads to a match.
    pub(super) fn metro_search_faded(&self, node: u32) -> bool {
        self.views.metro.search.marks.get(node as usize).is_some_and(|&m| m == 0)
    }

    /// Node `node` matches the search.
    pub(super) fn metro_matches(&self, node: u32) -> bool {
        self.views.metro.search.marks.get(node as usize).is_some_and(|&m| m & MATCHES != 0)
    }

    /// Whether the search has a station to go to.
    pub(in crate::list) fn metro_has_matches(&self) -> bool {
        self.is_metro() && !self.views.metro.search.stations.is_empty()
    }

    /// Next (`forward`) or previous matching station after the focused one (else "YOU", else the top) in the map's
    /// order, wrapping around: it is selected and scrolled into view.
    pub(in crate::list) fn metro_go_to_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let sr = &self.views.metro.search;
        if sr.stations.is_empty() || sr.rank.len() != self.views.metro.map.stations.len() {
            return;
        }
        let current = self.views.metro.cursor_station().or(self.views.metro.here).unwrap_or(0);
        let at = sr.rank[current as usize];
        // The matching stations are in the map's order already.
        let target = if forward {
            sr.stations.iter().find(|&&s| sr.rank[s as usize] > at).or(sr.stations.first())
        } else {
            sr.stations.iter().rev().find(|&&s| sr.rank[s as usize] < at).or(sr.stations.last())
        };
        if let Some(&s) = target {
            self.views.metro.board.focus = false;
            self.metro_key_go(s, Modifiers::none(), cx);
        }
    }
}
