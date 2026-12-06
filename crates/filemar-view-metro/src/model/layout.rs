//! The metro map's layout: a route map, not the whole tree. Each subfolder of the top station starts a line, and a
//! line runs on through its folder's main child (the subfolder with the most folders below it), so a line reads one
//! long path down the tree. Besides the main child only the way to "YOU" branches off a line, and the "YOU" station
//! shows its subfolders (where one can go next). The top and "YOU" show at most [`Metrics::fold`] subfolders (those
//! with the most folders below them, in their order, always with the way to "YOU"), fanned out evenly to both sides
//! of the middle one; how many they leave out is the station's [`Station::hidden`] count. An unfolded folder shows
//! all its subfolders the same way, wherever it stands.
//!
//! Stations stand on levels (one per folder level below the top) and are packed side by side by their subtrees'
//! contours (a subtree only takes room on the levels it reaches), one pass from the deepest stations up. A line runs
//! straight from a station to each of its children: the main child stands straight below it, the others to its
//! sides in their order. Since subtrees keep their order on every level, no two lines cross.

use super::metrics::Metrics;
use filemar_fs::tree::{Contents, NodeId, Tree};
use filemar_ui_base::axis::Orientation;
use std::ops::Range;

/// No line color: the top station, and the "+n" station of the top.
pub(crate) const NO_LINE: u32 = u32::MAX;
/// No station: the top's parent, the main child of a station without children.
pub(crate) const NO_STATION: u32 = u32::MAX;
/// The tree node of the map's top folder.
pub(crate) const TOP_NODE: NodeId = NodeId::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StationKind {
    /// The map's top folder.
    Top,
    /// A folder on a line.
    Stop,
}

/// The side of a station its label stands on: before it (left, in left to right above) or after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Before,
    After,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Station {
    /// The folder's node in the tree (`None`: its folder is gone from a new tree, until the map is laid out again).
    pub node: Option<NodeId>,
    /// The parent station ([`NO_STATION`]: the top).
    pub parent: u32,
    pub level: u8,
    pub d: f32,
    pub b: f32,
    /// The line color (index into the view's line palette, [`NO_LINE`]: none).
    pub line: u32,
    pub kind: StationKind,
    pub side: Side,
    /// The child stations, consecutive; the main child among them ([`NO_STATION`]: no children).
    pub first: u32,
    pub count: u32,
    pub main: u32,
    /// Subfolders the map leaves out.
    pub hidden: u32,
}

impl Station {
    pub(crate) fn children(&self) -> Range<u32> {
        self.first..self.first + self.count
    }

    /// The radius of the station's circle.
    pub(crate) fn radius(&self, m: &Metrics) -> f32 {
        match self.kind {
            StationKind::Top => m.top_radius,
            StationKind::Stop => m.stop_radius,
        }
    }
}

/// The laid out map: stations in breadth-first order (children after their parent, consecutive), the depth of
/// every level and the breadth of everything (labels included, except the top's).
#[derive(Clone, Debug, Default)]
pub(crate) struct Map {
    pub stations: Vec<Station>,
    pub levels: Vec<f32>,
    pub breadth: (f32, f32),
}

impl Map {
    pub(crate) fn depth(&self) -> f32 {
        self.levels.last().copied().unwrap_or(0.0)
    }

    /// The station of tree node `node`, if shown.
    pub(crate) fn station_of(&self, node: NodeId) -> Option<u32> {
        self.stations.iter().position(|s| s.node == Some(node)).map(|s| s as u32)
    }
}

/// Lays out the route map of the tree's folders below node 0, with "YOU" at node `here` (if read) and the folders
/// `unfolded` showing all their subfolders. `labels` are the label widths per node (already as short as they will
/// be drawn).
pub(crate) fn layout(
    tree: &Tree,
    labels: &[f32],
    here: Option<NodeId>,
    unfolded: &[NodeId],
    orientation: Orientation,
    m: &Metrics,
) -> Map {
    let mut map = Map::default();
    let n = tree.nodes().len();
    if n == 0 {
        return map;
    }
    // Folders below each node; a child always comes after its parent.
    let mut below = vec![0u32; n];
    for i in (1..n).rev() {
        let node = &tree.nodes()[i];
        if node.is_folder()
            && let Some(parent) = node.parent
        {
            below[parent.index()] += below[i] + 1;
        }
    }
    // The way from the top to "YOU".
    let mut way = vec![false; n];
    let mut w = here;
    while let Some(node) = w.filter(|w| w.index() < n) {
        way[node.index()] = true;
        w = tree[node].parent;
    }
    let pick = Pick { tree, below: &below, way: &way, here, unfolded, orientation, m };
    pick.stations(&mut map);
    let (offsets, breadth) = pack(&map, labels, orientation, m);
    map.breadth = breadth;
    let levels = map.stations.iter().map(|s| s.level as usize).max().unwrap_or(0) + 1;
    // The first level gets more room: the top's lines fan out widest.
    map.levels = (0..levels).map(|l| if l == 0 { 0.0 } else { m.top_gap + (l - 1) as f32 * m.level_gap }).collect();
    for (s, &off) in offsets.iter().enumerate() {
        let st = map.stations[s];
        let b = if st.parent == NO_STATION { 0.0 } else { map.stations[st.parent as usize].b + off };
        let st = &mut map.stations[s];
        (st.d, st.b) = (map.levels[st.level as usize], b);
    }
    map
}

/// What decides which folders become stations.
struct Pick<'a> {
    tree: &'a Tree,
    /// Folders below each node, and whether a node is on the way to "YOU".
    below: &'a [u32],
    way: &'a [bool],
    here: Option<NodeId>,
    unfolded: &'a [NodeId],
    orientation: Orientation,
    m: &'a Metrics,
}

impl Pick<'_> {
    /// Sorts the bigger subtree first (ties: the first in order).
    fn bigger(&self, c: NodeId) -> (std::cmp::Reverse<u32>, NodeId) {
        (std::cmp::Reverse(self.below[c.index()]), c)
    }

    /// Builds the stations breadth first: of each folder the subfolders the map shows and its main child.
    fn stations(&self, map: &mut Map) {
        let station = |node, parent, level, line, side, kind| Station {
            node,
            parent,
            level,
            d: 0.0,
            b: 0.0,
            line,
            kind,
            side,
            first: 0,
            count: 0,
            main: NO_STATION,
            hidden: 0,
        };
        map.stations.push(station(Some(TOP_NODE), NO_STATION, 0, NO_LINE, Side::After, StationKind::Top));
        let mut dirs: Vec<NodeId> = Vec::new();
        let mut shown: Vec<NodeId> = Vec::new();
        let mut i = 0;
        while i < map.stations.len() {
            let st = map.stations[i];
            i += 1;
            let Some(folder) = st.node else { continue };
            let range = self.tree[folder].contents().map(Contents::folders).unwrap_or_default();
            dirs.clear();
            dirs.extend(range.filter(|&c| self.tree[c].is_folder()));
            let Some(&main) = dirs.iter().min_by_key(|&&c| self.bigger(c)) else { continue };
            let all = self.unfolded.contains(&folder);
            let open = all || st.level == 0 || Some(folder) == self.here;
            shown.clear();
            if open {
                // All subfolders up to the fold, the biggest first, always with the way to "YOU".
                shown.extend_from_slice(&dirs);
                if !all && shown.len() > self.m.fold {
                    shown.sort_unstable_by_key(|&c| (!self.way[c.index()], self.bigger(c)));
                    shown.truncate(self.m.fold);
                    shown.sort_unstable();
                }
            } else {
                shown.push(main);
                if let Some(t) = dirs.iter().copied().find(|&c| self.way[c.index()] && c != main) {
                    shown.push(t);
                    shown.sort_unstable();
                }
            }
            let hidden = (dirs.len() - shown.len()) as u32;
            // An open station fans out evenly; on a line the biggest subfolder goes on straight.
            let main_pos = if open {
                (shown.len() - 1) / 2
            } else {
                (0..shown.len()).min_by_key(|&k| self.bigger(shown[k])).unwrap_or(0)
            };
            let first = map.stations.len() as u32;
            for (k, &c) in shown.iter().enumerate() {
                let line = if st.level == 0 { k as u32 } else { st.line };
                let side = match self.orientation {
                    Orientation::Horizontal => Side::After,
                    Orientation::Vertical if st.level == 0 && k < main_pos => Side::Before,
                    Orientation::Vertical if st.level == 0 => Side::After,
                    Orientation::Vertical => st.side,
                };
                map.stations.push(station(Some(c), i as u32 - 1, st.level + 1, line, side, StationKind::Stop));
            }
            let count = map.stations.len() as u32 - first;
            let p = &mut map.stations[i - 1];
            (p.first, p.count, p.main, p.hidden) = (first, count, first + main_pos as u32, hidden);
        }
    }
}

/// The breadth station `st` takes on its level: its circle and its label.
fn extent(st: &Station, labels: &[f32], orientation: Orientation, m: &Metrics) -> (f32, f32) {
    let r = st.radius(m);
    let (mut lo, mut hi) = (-r, r);
    let w = st.node.and_then(|n| labels.get(n.index())).copied().unwrap_or(0.0);
    match (orientation, st.kind) {
        (_, StationKind::Top) => {}
        (Orientation::Vertical, _) if st.side == Side::Before => lo -= m.label_gap + w,
        (Orientation::Vertical, _) => hi += m.label_gap + w,
        (Orientation::Horizontal, _) => hi += m.label_gap + m.label_height,
    }
    (lo, hi)
}

/// Adds contour `c` (shifted by `off`) to the contour `acc`, level by level.
fn merge(acc: &mut Vec<(f32, f32)>, c: &[(f32, f32)], off: f32) {
    for (i, &(lo, hi)) in c.iter().enumerate() {
        match acc.get_mut(i) {
            Some(a) => *a = (a.0.min(lo + off), a.1.max(hi + off)),
            None => acc.push((lo + off, hi + off)),
        }
    }
}

/// Packs the subtrees from the deepest stations up; returns each station's breadth relative to its parent and the
/// whole map's breadth.
fn pack(map: &Map, labels: &[f32], orientation: Orientation, m: &Metrics) -> (Vec<f32>, (f32, f32)) {
    let n = map.stations.len();
    let mut offsets = vec![0.0f32; n];
    // Every subtree's contour (its extent per level, relative to its station) in one arena.
    let mut arena: Vec<(f32, f32)> = Vec::new();
    let mut ranges = vec![(0u32, 0u32); n];
    let mut acc: Vec<(f32, f32)> = Vec::new();
    for s in (0..n).rev() {
        let st = &map.stations[s];
        let e = extent(st, labels, orientation, m);
        let start = arena.len() as u32;
        if st.count == 0 {
            arena.push(e);
            ranges[s] = (start, start + 1);
            continue;
        }
        let contour = |c: u32| {
            let (a, b) = ranges[c as usize];
            a as usize..b as usize
        };
        acc.clear();
        acc.extend_from_slice(&arena[contour(st.main)]);
        for c in st.main + 1..st.first + st.count {
            let off = arena[contour(c)]
                .iter()
                .zip(&acc)
                .map(|(&(lo, _), &(_, hi))| hi - lo + m.sibling_gap)
                .fold(f32::MIN, f32::max);
            offsets[c as usize] = off;
            merge(&mut acc, &arena[contour(c)], off);
        }
        for c in (st.first..st.main).rev() {
            let off = arena[contour(c)]
                .iter()
                .zip(&acc)
                .map(|(&(_, hi), &(lo, _))| lo - hi - m.sibling_gap)
                .fold(f32::MAX, f32::min);
            offsets[c as usize] = off;
            merge(&mut acc, &arena[contour(c)], off);
        }
        arena.push(e);
        arena.extend_from_slice(&acc);
        ranges[s] = (start, arena.len() as u32);
    }
    // The whole map's breadth: the top's contour.
    let (a, b) = ranges[0];
    let breadth = arena[a as usize..b as usize].iter().fold((0.0f32, 0.0f32), |r, e| (r.0.min(e.0), r.1.max(e.1)));
    (offsets, breadth)
}
