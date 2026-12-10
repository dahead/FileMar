//! What the metro map shows of its stations beyond the tree's shape, worked out once per change of its source, never
//! per frame: the cut folders (the clipboard's cut mark), each folder's color (its own or its nearest colored
//! ancestor's, which its line takes), the tags the tag index knows (read with the scan), and the search: the text
//! type-ahead collects while it is typed, else the filter's, matched against the scan's lowercase names
//! (type-ahead: names starting with it, the filter: names containing it or matching its wildcards). The search moves
//! nothing: a station that neither matches nor leads to a match fades and loses its name, a matching one gets the
//! accent ring, and next and previous match (Ctrl+G, Ctrl+Shift+G) go through the matching stations in the map's
//! order (down each line before the next one).

use super::node_of;
use crate::model::{Map, StationId};
use filemar_core::folder_colors::Rgb;
use filemar_core::step::Step;
use filemar_fs::tags::TagSet;
use filemar_fs::tree::{NodeFlag, NodeId, Tree};
use filemar_view::list_facts::FindQuery;
use filemar_view::node_tags::NodeTags;
use filemar_view::view_cx::ViewMut;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// The tree under the map: its top folder, the tree, and its count by arrival.
#[derive(Clone, Copy)]
pub(super) struct MapTree<'a> {
    pub(super) anchor: &'a Path,
    pub(super) tree: &'a Tree,
    pub(super) arrival: u64,
}

/// What the cut folders were found for: the version of the cut mark (`None`: nothing is cut) and the tree.
#[derive(Clone, Copy, PartialEq, Eq)]
struct CutKey {
    cut: Option<u64>,
    tree: u64,
}

/// What the folder colors follow: their version and the tree.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ColorsKey {
    colors: u64,
    tree: u64,
}

/// What the tag sets follow: the count of changes of the nodes' tags (a settings change forgets the key).
#[derive(Clone, Copy, PartialEq, Eq)]
struct SetsKey {
    values: u64,
}

#[derive(Default)]
pub(super) struct States {
    /// Cut folders (nodes).
    cut: HashSet<NodeId>,
    cut_key: Option<CutKey>,
    /// Each node's folder color (empty without colors).
    colors: Vec<Option<Rgb>>,
    colors_key: Option<ColorsKey>,
    /// The tags of nodes and a counter of their changes; their tag sets (only of tagged nodes).
    tag_values: NodeTags,
    values_version: u64,
    sets: HashMap<NodeId, TagSet>,
    sets_key: Option<SetsKey>,
}

/// What the search says of a node, from the least to the most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    /// It neither matches nor leads to a match.
    Out,
    /// A node below it matches.
    Leads,
    Matches,
}

/// What the search's marks were found for: the tree (counted by arrival) and the count of layouts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SearchKey {
    pub(super) tree: u64,
    pub(super) layout: u64,
}

/// A search's findings: what it looked for and where, the mark of every node, the matching stations in the map's
/// order, and each station's place in that order.
struct Found {
    query: FindQuery<String>,
    key: SearchKey,
    marks: Vec<Mark>,
    stations: Vec<StationId>,
    rank: Vec<u32>,
}

/// The search on the map (`None`: none).
#[derive(Default)]
pub(super) struct Search {
    found: Option<Found>,
}

impl States {
    /// Brings the cut folders, the folder colors and the tag sets of the tree `under` the map up to date (only
    /// what changed).
    pub(super) fn sync(&mut self, vcx: &ViewMut<'_>, cx: &gpui::App, under: MapTree<'_>) {
        let MapTree { anchor, tree, arrival } = under;
        let prefs = vcx.host().prefs(cx);
        let s = self;
        let cut = vcx.host().cut_marks(cx);
        let key = CutKey { cut: cut.map(|c| c.version), tree: arrival };
        if s.cut_key != Some(key) {
            s.cut_key = Some(key);
            s.cut.clear();
            if let Some(cut) = cut
                && let Some(folder) = node_of(tree, anchor, cut.folder)
            {
                s.cut.extend(tree.children(folder).filter(|&c| cut.names.contains(tree.name(c))));
            }
        }
        let colors = &prefs.folder_colors;
        let key = ColorsKey { colors: colors.version(), tree: arrival };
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
        let key = SetsKey { values: s.values_version };
        if s.sets_key != Some(key) {
            s.sets_key = Some(key);
            let sets = s.tag_values.iter().map(|(n, tags)| (*n, prefs.tags.set_of(tags)));
            s.sets = sets.filter(|(_, set)| !set.is_empty()).collect();
        }
    }

    /// The settings changed: the tag list may be another, so the tag sets are worked out again.
    pub(super) fn settings_changed(&mut self) {
        self.sets_key = None;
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

impl Found {
    /// The matches of `query` in `tree`, and the matching stations of `map`.
    fn new(query: FindQuery<&str>, tree: &Tree, map: &Map, key: SearchKey) -> Found {
        let matches = query.matcher();
        let mut marks = vec![Mark::Out; tree.nodes().len()];
        // Children come after their parents: one pass from the end carries "leads to a match" up.
        for id in tree.ids().skip(1).rev() {
            let i = id.index();
            if matches(tree.lower(id)) {
                marks[i] = Mark::Matches;
            }
            if marks[i] != Mark::Out
                && let Some(parent) = tree[id].parent
            {
                marks[parent.index()] = marks[parent.index()].max(Mark::Leads);
            }
        }
        let mut found =
            Found { query: query.to_owned(), key, marks, stations: Vec::new(), rank: vec![0; map.stations.len()] };
        found.rank_matches(map);
        found
    }

    /// The matching stations in the map's order: depth first from the top, children in their order.
    fn rank_matches(&mut self, map: &Map) {
        let mut stack = vec![StationId::TOP];
        let mut next = 0;
        while let Some(s) = stack.pop() {
            let Some(st) = map.get(s) else { continue };
            self.rank[s.index()] = next;
            next += 1;
            if st.node.is_some_and(|n| self.mark(n) == Some(Mark::Matches)) {
                self.stations.push(s);
            }
            stack.extend(st.children.rev());
        }
    }

    fn mark(&self, node: NodeId) -> Option<Mark> {
        self.marks.get(node.index()).copied()
    }
}

impl Search {
    /// Finds the matches of `query` in `tree` again when the query, the tree or the layout (`key`) changed; `map`
    /// is the layout.
    pub(super) fn sync(&mut self, query: Option<FindQuery<&str>>, tree: &Tree, map: &Map, key: SearchKey) {
        let same = match (&self.found, query) {
            (Some(found), Some(query)) => found.key == key && found.query.as_ref() == query,
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if !same {
            self.found = query.map(|query| Found::new(query, tree, map, key));
        }
    }

    fn mark(&self, node: NodeId) -> Option<Mark> {
        self.found.as_ref()?.mark(node)
    }

    /// The search leaves node `node` out: it neither matches nor leads to a match.
    pub(super) fn faded(&self, node: NodeId) -> bool {
        self.mark(node) == Some(Mark::Out)
    }

    /// Node `node` matches the search.
    pub(super) fn matches(&self, node: NodeId) -> bool {
        self.mark(node) == Some(Mark::Matches)
    }

    /// Whether the search has a station to go to.
    pub(super) fn has_matches(&self) -> bool {
        self.found.as_ref().is_some_and(|found| !found.stations.is_empty())
    }

    /// The matching station one `step` from station `current` of `map` in the map's order, wrapping around.
    pub(super) fn next_match(&self, map: &Map, current: StationId, step: Step) -> Option<StationId> {
        let found = self.found.as_ref().filter(|found| found.rank.len() == map.stations.len())?;
        let rank = |s: &StationId| found.rank[s.index()];
        let at = rank(&current);
        // The matching stations are in the map's order already.
        let target = match step {
            Step::Next => found.stations.iter().find(|s| rank(s) > at).or(found.stations.first()),
            Step::Previous => found.stations.iter().rev().find(|s| rank(s) < at).or(found.stations.last()),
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
