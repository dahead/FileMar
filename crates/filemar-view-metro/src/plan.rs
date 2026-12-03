//! The map's layout and what it was made for: the tree (counted by arrival), the orientation, the node of "YOU" and
//! the count of folds; the map itself, a count of the layouts made (the list items of the stations are found again
//! for a new one), the width of every node's label as drawn, the station of the tab's folder ("YOU"), and the
//! folders (tree nodes) that show all their subfolders with a count of their changes.

use crate::model::Map;
use filemar_fs::tree::NONE;
use filemar_ui_base::axis::Orientation;

/// What a layout was made for: the tree's arrival, the orientation, the node of "YOU" and the count of folds.
pub(super) type PlanKey = (u64, Orientation, Option<u32>, u64);

#[derive(Default)]
pub(super) struct Plan {
    built: Option<PlanKey>,
    map: Map,
    layouts: u64,
    labels: Vec<f32>,
    here: Option<u32>,
    unfolded: Vec<u32>,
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
    pub(super) fn key(&self, trees: u64, orientation: Orientation, node: Option<u32>) -> PlanKey {
        (trees, orientation, node, self.folds)
    }

    pub(super) fn orientation(&self) -> Orientation {
        self.built.map_or(Orientation::Horizontal, |b| b.1)
    }

    pub(super) fn layouts(&self) -> u64 {
        self.layouts
    }

    pub(super) fn here(&self) -> Option<u32> {
        self.here
    }

    /// The station of tree node `node` on the map (the keyboard focus's station, if on the map).
    pub(super) fn station(&self, node: Option<u32>) -> Option<u32> {
        node.and_then(|n| self.map.station_of(n))
    }

    pub(super) fn labels(&self) -> &[f32] {
        &self.labels
    }

    /// The labels' widths, refilled for a new tree or orientation.
    pub(super) fn labels_mut(&mut self) -> &mut Vec<f32> {
        &mut self.labels
    }

    pub(super) fn unfolded(&self) -> &[u32] {
        &self.unfolded
    }

    /// `map` laid out for `key`: returns the old map.
    pub(super) fn set_map(&mut self, key: PlanKey, map: Map) -> Map {
        let old = std::mem::replace(&mut self.map, map);
        self.built = Some(key);
        self.layouts += 1;
        self.here = key.2.and_then(|n| self.map.station_of(n));
        old
    }

    /// Another anchor: no "YOU", nothing unfolded.
    pub(super) fn reset(&mut self) {
        self.here = None;
        self.unfolded.clear();
    }

    /// A new tree of the same anchor: the stations, the unfolded folders and "YOU" name its nodes (`node` maps an
    /// old node to the new one, gone ones to [`NONE`]).
    pub(super) fn remap(&mut self, node: impl Fn(u32) -> u32) {
        for st in &mut self.map.stations {
            st.node = node(st.node);
        }
        self.unfolded.iter_mut().for_each(|n| *n = node(*n));
        self.unfolded.retain(|&n| n != NONE);
        if let Some(built) = &mut self.built {
            built.2 = built.2.map(&node).filter(|&n| n != NONE);
        }
    }

    /// Shows all of folder `node`'s subfolders.
    pub(super) fn unfold(&mut self, node: u32) {
        if !self.unfolded.contains(&node) {
            self.unfolded.push(node);
            self.folds += 1;
        }
    }

    /// Prunes the subfolders of `nodes` again.
    pub(super) fn fold(&mut self, nodes: &[u32]) {
        self.unfolded.retain(|n| !nodes.contains(n));
        self.folds += 1;
    }
}
