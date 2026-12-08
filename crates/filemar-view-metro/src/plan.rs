//! The map's layout and what it was made for: the tree (counted by arrival), the orientation, the node of "YOU" and
//! the count of folds; the map itself, a count of the layouts made (the list items of the stations are found again
//! for a new one), the width of every node's label as drawn, the station of the tab's folder ("YOU"), and the
//! folders (tree nodes) that show all their subfolders with a count of their changes.

use crate::model::{Map, StationId};
use filemar_fs::tree::NodeId;
use filemar_ui_base::axis::Orientation;

/// What a layout was made for: the tree (counted by arrival), the orientation, the node of "YOU" and the count of
/// folds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PlanKey {
    pub(super) tree: u64,
    pub(super) orientation: Orientation,
    pub(super) here: Option<NodeId>,
    folds: u64,
}

impl PlanKey {
    /// Whether the labels measured for `self` fit a layout for `other`: the same tree in the same orientation.
    pub(super) fn same_labels(self, other: PlanKey) -> bool {
        self.tree == other.tree && self.orientation == other.orientation
    }
}

#[derive(Default)]
pub(super) struct Plan {
    built: Option<PlanKey>,
    map: Map,
    layouts: u64,
    labels: Vec<f32>,
    here: Option<StationId>,
    unfolded: Vec<NodeId>,
    folds: u64,
}

impl Plan {
    pub(super) fn map(&self) -> &Map {
        &self.map
    }

    pub(super) fn built(&self) -> Option<PlanKey> {
        self.built
    }

    /// The key of a layout of tree arrival `trees` in `orientation` with "YOU" at `node`.
    pub(super) fn key(&self, trees: u64, orientation: Orientation, node: Option<NodeId>) -> PlanKey {
        PlanKey { tree: trees, orientation, here: node, folds: self.folds }
    }

    pub(super) fn orientation(&self) -> Orientation {
        self.built.map_or(Orientation::Horizontal, |b| b.orientation)
    }

    pub(super) fn layouts(&self) -> u64 {
        self.layouts
    }

    pub(super) fn here(&self) -> Option<StationId> {
        self.here
    }

    /// The station of tree node `node` on the map (the keyboard focus's station, if on the map).
    pub(super) fn station(&self, node: Option<NodeId>) -> Option<StationId> {
        node.and_then(|n| self.map.station_of(n))
    }

    pub(super) fn labels(&self) -> &[f32] {
        &self.labels
    }

    /// The labels' widths, refilled for a new tree or orientation.
    pub(super) fn labels_mut(&mut self) -> &mut Vec<f32> {
        &mut self.labels
    }

    pub(super) fn unfolded(&self) -> &[NodeId] {
        &self.unfolded
    }

    /// `map` laid out for `key`: returns the old map.
    pub(super) fn set_map(&mut self, key: PlanKey, map: Map) -> Map {
        let old = std::mem::replace(&mut self.map, map);
        self.built = Some(key);
        self.layouts += 1;
        self.here = key.here.and_then(|n| self.map.station_of(n));
        old
    }

    /// Another anchor: no "YOU", nothing unfolded.
    pub(super) fn reset(&mut self) {
        self.here = None;
        self.unfolded.clear();
    }

    /// A new tree of the same anchor: the stations, the unfolded folders and "YOU" name its nodes (`node` maps an
    /// old node to the new one, gone ones to `None`).
    pub(super) fn remap(&mut self, node: impl Fn(NodeId) -> Option<NodeId>) {
        for st in &mut self.map.stations {
            st.node = st.node.and_then(&node);
        }
        self.unfolded = self.unfolded.iter().filter_map(|&n| node(n)).collect();
        if let Some(built) = &mut self.built {
            built.here = built.here.and_then(&node);
        }
    }

    /// Shows all of folder `node`'s subfolders.
    pub(super) fn unfold(&mut self, node: NodeId) {
        if !self.unfolded.contains(&node) {
            self.unfolded.push(node);
            self.folds += 1;
        }
    }

    /// Prunes the subfolders of `nodes` again.
    pub(super) fn fold(&mut self, nodes: &[NodeId]) {
        self.unfolded.retain(|n| !nodes.contains(n));
        self.folds += 1;
    }
}
