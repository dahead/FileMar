//! What the metro map shows of its stations beyond the tree's shape, worked out once per change of its source, never
//! per frame: the cut folders (the clipboard's cut mark), each folder's color (its own or its nearest colored
//! ancestor's, which its line takes), the tags the tag index knows (read with the scan), and the search: the text
//! type-ahead collects while it is typed, else the filter's, matched against the scan's lowercase names
//! (type-ahead: names starting with it, the filter: names containing it or matching its wildcards). The search moves
//! nothing: a station that neither matches nor leads to a match fades and loses its name, a matching one gets the
//! accent ring, and next and previous match (Ctrl+G, Ctrl+Shift+G) go through the matching stations in the map's
//! order (down each line before the next one).

use super::node_of;
use crate::model::Map;
use filemar_core::folder_colors::Rgb;
use filemar_core::step::Step;
use filemar_fs::listing::TextFilter;
use filemar_fs::tags::TagSet;
use filemar_fs::tree::{NodeFlag, NodeId, Tree};
use filemar_view::node_tags::NodeTags;
use filemar_view::view_cx::ViewMut;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// A node matches the search, or one below it does.
const MATCHES: u8 = 2;
const LEADS: u8 = 1;

#[derive(Default)]
pub(super) struct States {
    /// Cut folders (nodes), and the (cut version, trees) they were found for.
    cut: HashSet<NodeId>,
    cut_key: Option<(u64, u64)>,
    /// Each node's folder color (empty without colors), and the (colors version, trees) they follow.
    colors: Vec<Option<Rgb>>,
    colors_key: Option<(u64, u64)>,
    /// The tags of nodes and a counter of their changes; their tag sets (only of tagged nodes) and the (settings
    /// version, values version) those follow.
    tag_values: NodeTags,
    values_version: u64,
    sets: HashMap<NodeId, TagSet>,
    sets_key: Option<(u64, u64)>,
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

impl States {
    /// Brings the cut folders, the folder colors and the tag sets of `tree` (below `anchor`, counted `trees` by
    /// arrival) up to date (only what changed).
    pub(super) fn sync(&mut self, vcx: &ViewMut<'_>, cx: &gpui::App, (anchor, tree, trees): (&Path, &Tree, u64)) {
        let settings = vcx.host().settings(cx);
        let s = self;
        let cut = vcx.host().cut_marks(cx);
        let key = (cut.map_or(0, |c| c.version), trees);
        if s.cut_key != Some(key) {
            s.cut_key = Some(key);
            s.cut.clear();
            if let Some(cut) = cut
                && let Some(folder) = node_of(tree, anchor, cut.folder)
            {
                s.cut.extend(tree.children(folder).filter(|&c| cut.names.contains(tree.name(c))));
            }
        }
        let colors = &settings.list.folder_colors;
        let key = (colors.version(), trees);
        if s.colors_key != Some(key) {
            s.colors_key = Some(key);
            s.colors.clear();
            if !colors.is_empty() {
                // A parent always comes before its children, so its path and color are there when they come.
                let mut paths: Vec<std::path::PathBuf> = Vec::with_capacity(tree.nodes().len());
                for id in tree.ids() {
                    let (path, parent) = match tree[id].parent {
                        None => (anchor.to_path_buf(), colors.inherited(anchor)),
                        Some(p) => (paths[p.index()].join(tree.os_name(id)), s.colors[p.index()]),
                    };
                    s.colors.push(if tree[id].parent.is_none() { parent } else { colors.get(&path).or(parent) });
                    paths.push(path);
                }
            }
        }
        let key = (vcx.host().settings_version(cx), s.values_version);
        if s.sets_key != Some(key) {
            s.sets_key = Some(key);
            let list = settings.list.tags.clone().unwrap_or_default();
            let sets = s.tag_values.iter().map(|(n, tags)| (*n, list.set_of(tags)));
            s.sets = sets.filter(|(_, set)| !set.is_empty()).collect();
        }
    }

    /// Whether node `node` is cut.
    pub(super) fn cut(&self, node: NodeId) -> bool {
        !self.cut.is_empty() && self.cut.contains(&node)
    }

    /// The color the user gave the folder of node `node` (or its nearest colored ancestor).
    pub(super) fn color(&self, node: NodeId) -> Option<Rgb> {
        self.colors.get(node.index()).copied().flatten()
    }

    /// The tags of node `node`.
    pub(super) fn tags(&self, node: NodeId) -> TagSet {
        self.sets.get(&node).copied().unwrap_or_default()
    }

    /// The tags of the nodes.
    pub(super) fn node_tags(&self) -> &NodeTags {
        &self.tag_values
    }

    /// The tags of a new tree's nodes.
    pub(super) fn set_node_tags(&mut self, tags: NodeTags) {
        if !(tags.is_empty() && self.tag_values.is_empty()) {
            self.tag_values = tags;
            self.values_version += 1;
        }
    }
}

impl Search {
    /// Finds the matches of `query` (the text and whether it is a prefix) in `tree` again when the text, the tree
    /// or the layout (`key`: the tree's arrival and the count of layouts) changed; `map` is the layout.
    pub(super) fn sync(&mut self, query: Option<(&str, bool)>, tree: &Tree, map: &Map, key: (u64, u64)) {
        let key = Some(key);
        let same = match query {
            Some((text, prefix)) => self.key == key && self.prefix == prefix && self.text == text,
            None => self.text.is_empty(),
        };
        if same {
            return;
        }
        let sr = self;
        (sr.key, sr.prefix) = (key, query.is_some_and(|q| q.1));
        sr.text.clear();
        sr.marks.clear();
        sr.stations.clear();
        if let Some((text, prefix)) = query {
            sr.text.push_str(text);
            let filter = if prefix { None } else { TextFilter::new(text) };
            let matches = |lower: &str| {
                if prefix { lower.starts_with(text) } else { filter.as_ref().is_some_and(|f| f.matches(lower)) }
            };
            sr.marks.resize(tree.nodes().len(), 0);
            // Children come after their parents: one pass from the end carries "leads to a match" up.
            for id in tree.ids().skip(1).rev() {
                let i = id.index();
                if matches(tree.lower(id)) {
                    sr.marks[i] |= MATCHES | LEADS;
                }
                if sr.marks[i] != 0
                    && let Some(parent) = tree[id].parent
                {
                    sr.marks[parent.index()] |= LEADS;
                }
            }
            sr.rank_matches(map);
        }
    }

    /// The matching stations in the map's order: depth first from the top, children in their order.
    fn rank_matches(&mut self, map: &Map) {
        let stations = &map.stations;
        self.rank.clear();
        self.rank.resize(stations.len(), 0);
        let mut stack = vec![0u32];
        let mut next = 0;
        while let Some(s) = stack.pop() {
            let Some(st) = stations.get(s as usize) else { continue };
            self.rank[s as usize] = next;
            next += 1;
            if st.node.and_then(|n| self.marks.get(n.index())).is_some_and(|&m| m & MATCHES != 0) {
                self.stations.push(s);
            }
            stack.extend(st.children().rev());
        }
    }

    /// The search leaves node `node` out: it neither matches nor leads to a match.
    pub(super) fn faded(&self, node: NodeId) -> bool {
        self.marks.get(node.index()).is_some_and(|&m| m == 0)
    }

    /// Node `node` matches the search.
    pub(super) fn matches(&self, node: NodeId) -> bool {
        self.marks.get(node.index()).is_some_and(|&m| m & MATCHES != 0)
    }

    /// Whether the search has a station to go to.
    pub(super) fn has_matches(&self) -> bool {
        !self.stations.is_empty()
    }

    /// The matching station one `step` from station `current` in the map's order (of a map of `stations`
    /// stations), wrapping around.
    pub(super) fn next_match(&self, stations: usize, current: u32, step: Step) -> Option<u32> {
        if self.stations.is_empty() || self.rank.len() != stations {
            return None;
        }
        let at = self.rank[current as usize];
        // The matching stations are in the map's order already.
        let target = match step {
            Step::Next => self.stations.iter().find(|&&s| self.rank[s as usize] > at).or(self.stations.first()),
            Step::Previous => {
                self.stations.iter().rev().find(|&&s| self.rank[s as usize] < at).or(self.stations.last())
            }
        };
        target.copied()
    }
}

/// Whether node `node` of `tree` carries the scan's flag `flag`.
pub(super) fn flag(tree: Option<&Tree>, node: NodeId, flag: NodeFlag) -> bool {
    tree.and_then(|t| t.get(node)).is_some_and(|n| n.flags.has(flag))
}

/// Whether node `node` of `tree` is hidden.
pub(super) fn hidden(tree: Option<&Tree>, node: NodeId) -> bool {
    flag(tree, node, NodeFlag::Hidden)
}
