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

/// The tree node of the map's top folder.
pub(crate) const TOP_NODE: NodeId = NodeId::new(0);

/// A station of a [`Map`]: its position in [`Map::stations`]. It means nothing for another map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct StationId(u32);

impl StationId {
    /// The map's top station.
    pub(crate) const TOP: StationId = StationId(0);

    fn from_usize(i: usize) -> StationId {
        StationId(i as u32)
    }

    /// The position in [`Map::stations`], also used for side tables kept by station.
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// Consecutive stations of a map (the children of one station).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct StationRange {
    start: u32,
    end: u32,
}

impl StationRange {
    pub(crate) fn is_empty(self) -> bool {
        self.start >= self.end
    }

    pub(crate) fn contains(self, s: StationId) -> bool {
        (self.start..self.end).contains(&s.0)
    }

    /// The station before `s` among them.
    pub(crate) fn before(self, s: StationId) -> Option<StationId> {
        (self.contains(s) && s.0 > self.start).then(|| StationId(s.0 - 1))
    }

    /// The station after `s` among them.
    pub(crate) fn after(self, s: StationId) -> Option<StationId> {
        (self.contains(s) && s.0 + 1 < self.end).then(|| StationId(s.0 + 1))
    }

    /// Those before `s`, and those after it.
    fn split_at(self, s: StationId) -> (StationRange, StationRange) {
        (StationRange { start: self.start, end: s.0 }, StationRange { start: s.0 + 1, end: self.end })
    }
}

impl Iterator for StationRange {
    type Item = StationId;

    fn next(&mut self) -> Option<StationId> {
        (self.start < self.end).then(|| {
            self.start += 1;
            StationId(self.start - 1)
        })
    }
}

impl DoubleEndedIterator for StationRange {
    fn next_back(&mut self) -> Option<StationId> {
        (self.start < self.end).then(|| {
            self.end -= 1;
            StationId(self.end)
        })
    }
}

/// A line of the map: its place among the top's lines, which the view takes its color by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineId(u32);

impl LineId {
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A point of the layout: `d` the depth (grows with the folder level), `b` the breadth across it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct MapPoint {
    pub d: f32,
    pub b: f32,
}

impl MapPoint {
    /// The point between this one and `to`, `t` of the way (0 to 1).
    pub(crate) fn toward(self, to: MapPoint, t: f32) -> MapPoint {
        MapPoint { d: self.d + (to.d - self.d) * t, b: self.b + (to.b - self.b) * t }
    }
}

/// A stretch of the breadth.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Span {
    pub lo: f32,
    pub hi: f32,
}

impl Span {
    fn shifted(self, by: f32) -> Span {
        Span { lo: self.lo + by, hi: self.hi + by }
    }

    /// The stretch covering both.
    fn with(self, other: Span) -> Span {
        Span { lo: self.lo.min(other.lo), hi: self.hi.max(other.hi) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StationKind {
    /// The map's top folder.
    Top,
    /// A folder on a line.
    Stop,
}

impl StationKind {
    /// The radius of the station's circle.
    fn radius(self, m: &Metrics) -> f32 {
        match self {
            StationKind::Top => m.top_radius,
            StationKind::Stop => m.stop_radius,
        }
    }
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
    /// The parent station (`None`: the top).
    pub parent: Option<StationId>,
    pub level: u8,
    pub at: MapPoint,
    /// The line it stands on (`None`: the top, which has none).
    pub line: Option<LineId>,
    pub kind: StationKind,
    pub side: Side,
    /// The child stations, and the main child among them (`None`: no children).
    pub children: StationRange,
    pub main: Option<StationId>,
    /// Subfolders the map leaves out.
    pub hidden: u32,
}

/// The laid out map: stations in breadth-first order (children after their parent, consecutive), the depth of
/// every level and the breadth of everything (labels included, except the top's).
#[derive(Clone, Debug, Default)]
pub(crate) struct Map {
    pub stations: Vec<Station>,
    pub levels: Vec<f32>,
    pub breadth: Span,
}

impl Map {
    pub(crate) fn depth(&self) -> f32 {
        self.levels.last().copied().unwrap_or(0.0)
    }

    /// Every station, the top first.
    pub(crate) fn ids(&self) -> StationRange {
        StationRange { start: 0, end: self.stations.len() as u32 }
    }

    /// Every station with its id, the top first.
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = (StationId, &Station)> {
        self.stations.iter().enumerate().map(|(s, st)| (StationId::from_usize(s), st))
    }

    pub(crate) fn get(&self, s: StationId) -> Option<&Station> {
        self.stations.get(s.index())
    }

    /// The station of tree node `node`, if shown.
    pub(crate) fn station_of(&self, node: NodeId) -> Option<StationId> {
        self.stations.iter().position(|s| s.node == Some(node)).map(StationId::from_usize)
    }

    /// The station after `s` in the map's order, the top after the last one.
    pub(crate) fn next_around(&self, s: StationId) -> StationId {
        StationId::from_usize((s.index() + 1) % self.stations.len().max(1))
    }
}

impl std::ops::Index<StationId> for Map {
    type Output = Station;

    fn index(&self, s: StationId) -> &Station {
        &self.stations[s.index()]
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
        // Parents come before their children, so the parent is placed already.
        let b = st.parent.map_or(0.0, |parent| map[parent].at.b + off);
        map.stations[s].at = MapPoint { d: map.levels[st.level as usize], b };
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
            node: Some(node),
            parent,
            level,
            at: MapPoint::default(),
            line,
            kind,
            side,
            children: StationRange::default(),
            main: None,
            hidden: 0,
        };
        map.stations.push(station(TOP_NODE, None, 0, None, Side::After, StationKind::Top));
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
            let parent = StationId::from_usize(i - 1);
            let first = map.stations.len() as u32;
            for (k, &c) in shown.iter().enumerate() {
                // Each subfolder of the top starts a line; below, a station stands on its parent's.
                let line = if st.level == 0 { Some(LineId(k as u32)) } else { st.line };
                let side = match self.orientation {
                    Orientation::Horizontal => Side::After,
                    Orientation::Vertical if st.level == 0 && k < main_pos => Side::Before,
                    Orientation::Vertical if st.level == 0 => Side::After,
                    Orientation::Vertical => st.side,
                };
                map.stations.push(station(c, Some(parent), st.level + 1, line, side, StationKind::Stop));
            }
            let p = &mut map.stations[i - 1];
            p.children = StationRange { start: first, end: first + shown.len() as u32 };
            (p.main, p.hidden) = (Some(StationId(first + main_pos as u32)), hidden);
        }
    }
}

/// The breadth station `st` takes on its level: its circle and its label.
fn extent(st: &Station, labels: &[f32], orientation: Orientation, m: &Metrics) -> Span {
    let r = st.kind.radius(m);
    let mut span = Span { lo: -r, hi: r };
    let w = st.node.and_then(|n| labels.get(n.index())).copied().unwrap_or(0.0);
    match (st.kind, orientation, st.side) {
        (StationKind::Top, _, _) => {}
        (StationKind::Stop, Orientation::Vertical, Side::Before) => span.lo -= m.label_gap + w,
        (StationKind::Stop, Orientation::Vertical, Side::After) => span.hi += m.label_gap + w,
        (StationKind::Stop, Orientation::Horizontal, _) => span.hi += m.label_gap + m.label_height,
    }
    span
}

/// Adds contour `c` (shifted by `off`) to the contour `acc`, level by level.
fn merge(acc: &mut Vec<Span>, c: &[Span], off: f32) {
    for (i, span) in c.iter().enumerate() {
        match acc.get_mut(i) {
            Some(a) => *a = a.with(span.shifted(off)),
            None => acc.push(span.shifted(off)),
        }
    }
}

/// Packs the subtrees from the deepest stations up; returns each station's breadth relative to its parent and the
/// whole map's breadth.
fn pack(map: &Map, labels: &[f32], orientation: Orientation, m: &Metrics) -> (Vec<f32>, Span) {
    let n = map.stations.len();
    let mut offsets = vec![0.0f32; n];
    // Every subtree's contour (its extent per level, relative to its station) in one arena, and where each
    // station's lies in it.
    let mut arena: Vec<Span> = Vec::new();
    let mut contours: Vec<std::ops::Range<usize>> = vec![0..0; n];
    let mut acc: Vec<Span> = Vec::new();
    for (s, st) in map.iter().rev() {
        let e = extent(st, labels, orientation, m);
        let start = arena.len();
        let Some(main) = st.main else {
            arena.push(e);
            contours[s.index()] = start..start + 1;
            continue;
        };
        let (before, after) = st.children.split_at(main);
        acc.clear();
        acc.extend_from_slice(&arena[contours[main.index()].clone()]);
        for c in after {
            let contour = &arena[contours[c.index()].clone()];
            let off = contour.iter().zip(&acc).map(|(c, a)| a.hi - c.lo + m.sibling_gap).fold(f32::MIN, f32::max);
            offsets[c.index()] = off;
            merge(&mut acc, contour, off);
        }
        for c in before.rev() {
            let contour = &arena[contours[c.index()].clone()];
            let off = contour.iter().zip(&acc).map(|(c, a)| a.lo - c.hi - m.sibling_gap).fold(f32::MAX, f32::min);
            offsets[c.index()] = off;
            merge(&mut acc, contour, off);
        }
        arena.push(e);
        arena.extend_from_slice(&acc);
        contours[s.index()] = start..arena.len();
    }
    // The whole map's breadth: the top's contour.
    let breadth = arena[contours[0].clone()].iter().fold(Span::default(), |all, e| all.with(*e));
    (offsets, breadth)
}
