//! The metro map's layout: stations on levels (one per folder level below the top station) and packed side by side.
//!
//! - **Main line:** of a station's shown subfolders the one with the most folders below it is its main child and
//!   stands straight below it, so long ways run straight; the others keep their order to its left and right.
//! - **Folding:** a station shows at most [`Metrics::fold`] subfolders (those with the most folders below them, in
//!   their order); the rest are one "+n" station at the far end.
//! - **Packing:** subtrees are placed side by side by their contours (a subtree only takes room on the levels it
//!   reaches), one pass over the tree from the deepest stations up.
//! - **Routing:** a side child's line leaves its parent with a straight stub, runs sideways on a track between the
//!   two levels, bends 45° towards the child and enters it straight. Neighbors of one color share stub and track;
//!   lines of another color get a stub and a track of their own (farther ones outside and higher), so nothing
//!   crosses. A station with more than one stub is drawn as a pill over them.

use super::{Metrics, Orientation, route};
use crate::scape::scan::{NONE, Tree};
use std::ops::Range;

/// No line color: the top station, and the "+n" station of the top.
pub const NO_LINE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StationKind {
    /// The map's top folder.
    Top,
    /// One shown subfolder.
    Stop,
    /// Two or more shown subfolders.
    Interchange,
    /// No shown subfolders: the line ends here.
    Terminus,
    /// Subfolders not shown, as one station.
    More(u32),
}

/// The side of a station its label stands on: before it (left, in left to right above) or after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

#[derive(Clone, Copy, Debug)]
pub struct Station {
    /// The folder's node in the tree (`NONE`: a "+n" station).
    pub node: u32,
    /// The parent station (`NONE`: the top).
    pub parent: u32,
    pub level: u8,
    pub d: f32,
    pub b: f32,
    /// The line color (index into the view's line palette, [`NO_LINE`]: none).
    pub line: u32,
    pub kind: StationKind,
    /// The breadth a pill covers, relative to `b` (`(0, 0)`: a circle).
    pub span: (f32, f32),
    pub side: Side,
    /// The child stations, consecutive; the main child among them (`NONE`: no children).
    pub first: u32,
    pub count: u32,
    pub main: u32,
    /// The line from the parent: its range in [`Map::points`].
    pub route: (u32, u32),
    /// Its stub and track at the parent: stub index (negative before the parent, 0 the middle) and track slot.
    stub: i32,
    slot: u32,
}

impl Station {
    pub fn children(&self) -> Range<u32> {
        self.first..self.first + self.count
    }

    /// The radius of the station's circle (or of the ends of its pill).
    pub fn radius(&self, m: &Metrics) -> f32 {
        match self.kind {
            StationKind::Top | StationKind::Interchange => m.interchange_radius,
            _ => m.stop_radius,
        }
    }
}

/// The laid out map: stations in breadth-first order (children after their parent, consecutive), the points of
/// their lines, and the extent of everything (labels included, except the top's).
#[derive(Clone, Debug, Default)]
pub struct Map {
    pub stations: Vec<Station>,
    pub points: Vec<[f32; 2]>,
    /// The depth of every level.
    pub levels: Vec<f32>,
    pub breadth: (f32, f32),
}

impl Map {
    /// The line from station `s`'s parent to it, as `(d, b)` points.
    pub fn route(&self, s: u32) -> &[[f32; 2]] {
        let (a, b) = self.stations[s as usize].route;
        &self.points[a as usize..b as usize]
    }

    pub fn depth(&self) -> f32 {
        self.levels.last().copied().unwrap_or(0.0)
    }

    /// The station of tree node `node`, if shown.
    pub fn station_of(&self, node: u32) -> Option<u32> {
        self.stations.iter().position(|s| s.node == node).map(|s| s as u32)
    }
}

/// Lays out the tree's folders below node 0. `labels` are the label widths per node (already as short as they will
/// be drawn).
pub fn layout(tree: &Tree, labels: &[f32], orientation: Orientation, m: &Metrics) -> Map {
    let mut map = Map::default();
    let n = tree.nodes.len();
    if n == 0 {
        return map;
    }
    // Folders below each node; a child always comes after its parent.
    let mut below = vec![0u32; n];
    for i in (1..n).rev() {
        let node = &tree.nodes[i];
        if node.is_folder() && node.parent != NONE {
            below[node.parent as usize] += below[i] + 1;
        }
    }
    stations(tree, &below, orientation, m, &mut map);
    let gaps = bands(&mut map, m);
    let (offsets, breadth) = pack(&map, labels, orientation, m);
    map.breadth = breadth;
    place(&mut map, &offsets, &gaps);
    routes(&mut map, m);
    map
}

/// Builds the stations breadth first: the shown subfolders of each folder, its main child, the "+n" station.
fn stations(tree: &Tree, below: &[u32], orientation: Orientation, m: &Metrics, map: &mut Map) {
    let station = |node, parent, level, line, side, kind| Station {
        node,
        parent,
        level,
        d: 0.0,
        b: 0.0,
        line,
        kind,
        span: (0.0, 0.0),
        side,
        first: 0,
        count: 0,
        main: NONE,
        route: (0, 0),
        stub: 0,
        slot: 0,
    };
    map.stations.push(station(0, NONE, 0, NO_LINE, Side::After, StationKind::Top));
    let mut shown: Vec<u32> = Vec::new();
    let mut i = 0;
    while i < map.stations.len() {
        let st = map.stations[i];
        i += 1;
        if st.node == NONE {
            continue;
        }
        let node = tree.nodes[st.node as usize];
        let dirs = node.first + node.files..node.first + node.files + node.dirs;
        shown.clear();
        shown.extend(dirs.filter(|&c| tree.nodes[c as usize].is_folder()));
        let mut more = 0;
        if shown.len() > m.fold {
            more = (shown.len() - m.fold) as u32;
            shown.sort_unstable_by_key(|&c| (std::cmp::Reverse(below[c as usize]), c));
            shown.truncate(m.fold);
            shown.sort_unstable();
        }
        let Some(main) = (0..shown.len()).min_by_key(|&k| (std::cmp::Reverse(below[shown[k] as usize]), k)) else {
            continue;
        };
        let first = map.stations.len() as u32;
        for (k, &c) in shown.iter().enumerate() {
            let line = if st.level == 0 { k as u32 } else { st.line };
            let side = match orientation {
                Orientation::LeftRight => Side::After,
                Orientation::TopDown if st.level == 0 => {
                    if k < main {
                        Side::Before
                    } else {
                        Side::After
                    }
                }
                Orientation::TopDown => st.side,
            };
            map.stations.push(station(c, i as u32 - 1, st.level + 1, line, side, StationKind::Stop));
        }
        if more > 0 {
            let side = if st.level == 0 { Side::After } else { st.side };
            map.stations.push(station(NONE, i as u32 - 1, st.level + 1, st.line, side, StationKind::More(more)));
        }
        let count = map.stations.len() as u32 - first;
        let p = &mut map.stations[i - 1];
        (p.first, p.count, p.main) = (first, count, first + main as u32);
    }
    for s in map.stations.iter_mut() {
        s.kind = match s.kind {
            StationKind::Stop if s.count >= 2 => StationKind::Interchange,
            StationKind::Stop if s.count == 0 => StationKind::Terminus,
            k => k,
        };
    }
}

/// Gives every side child its stub and track at its parent and every parent its pill; returns the gap below each
/// level.
fn bands(map: &mut Map, m: &Metrics) -> Vec<f32> {
    let mut gaps: Vec<f32> = Vec::new();
    for p in 0..map.stations.len() {
        let st = map.stations[p];
        if st.count == 0 {
            continue;
        }
        let main_line = map.stations[st.main as usize].line;
        let mut span = (0i32, 0i32);
        let mut deepest = 0u32;
        for dir in [-1i32, 1] {
            let side: Vec<u32> = if dir < 0 {
                (st.first..st.main).rev().collect()
            } else {
                (st.main + 1..st.first + st.count).collect()
            };
            // Runs of one color, nearest first.
            let mut runs: Vec<(u32, Range<usize>)> = Vec::new();
            for (k, &c) in side.iter().enumerate() {
                let line = map.stations[c as usize].line;
                match runs.last_mut() {
                    Some((l, r)) if *l == line => r.end = k + 1,
                    _ => runs.push((line, k..k + 1)),
                }
            }
            let merged = runs.first().is_some_and(|r| r.0 == main_line);
            let count = runs.len() as u32;
            for (k, (_, r)) in runs.iter().enumerate() {
                let stub = if merged { k as i32 } else { k as i32 + 1 } * dir;
                let slot = count - 1 - k as u32;
                for &c in &side[r.clone()] {
                    let s = &mut map.stations[c as usize];
                    (s.stub, s.slot) = (stub, slot);
                }
                span = (span.0.min(stub), span.1.max(stub));
            }
            deepest = deepest.max(count.saturating_sub(1));
        }
        map.stations[p].span = (span.0 as f32 * m.band, span.1 as f32 * m.band);
        let gap = m.stub + deepest as f32 * m.band + 2.0 * m.bend + m.entry;
        let level = st.level as usize;
        if gaps.len() <= level {
            gaps.resize(level + 1, m.level_gap);
        }
        gaps[level] = gaps[level].max(gap);
    }
    gaps
}

/// The breadth station `st` takes on its level: its circle or pill and its label.
fn extent(st: &Station, labels: &[f32], orientation: Orientation, m: &Metrics) -> (f32, f32) {
    let r = st.radius(m);
    let (mut lo, mut hi) = (st.span.0 - r, st.span.1 + r);
    let w = if st.node == NONE { m.more_label } else { labels.get(st.node as usize).copied().unwrap_or(0.0) };
    match (orientation, st.kind) {
        (_, StationKind::Top) => {}
        (Orientation::TopDown, _) if st.side == Side::Before => lo -= m.label_gap + w,
        (Orientation::TopDown, _) => hi += m.label_gap + w,
        (Orientation::LeftRight, _) => hi += m.label_gap + m.label_height,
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

/// Puts every station at its depth and breadth.
fn place(map: &mut Map, offsets: &[f32], gaps: &[f32]) {
    let levels = map.stations.iter().map(|s| s.level as usize).max().unwrap_or(0) + 1;
    map.levels.clear();
    let mut d = 0.0;
    for level in 0..levels {
        map.levels.push(d);
        d += gaps.get(level).copied().unwrap_or(0.0);
    }
    for (s, &off) in offsets.iter().enumerate() {
        let st = map.stations[s];
        let b = if st.parent == NONE { 0.0 } else { map.stations[st.parent as usize].b + off };
        let st = &mut map.stations[s];
        (st.d, st.b) = (map.levels[st.level as usize], b);
    }
}

/// The line of every station from its parent.
fn routes(map: &mut Map, m: &Metrics) {
    for s in 1..map.stations.len() {
        let st = map.stations[s];
        let p = map.stations[st.parent as usize];
        let start = map.points.len() as u32;
        if p.main == s as u32 {
            map.points.extend([[p.d, p.b], [st.d, st.b]]);
        } else {
            let sign = if st.b < p.b { -1.0 } else { 1.0 };
            let o = p.b + st.stub as f32 * m.band;
            let t = p.d + m.stub + st.slot as f32 * m.band;
            let across = (st.b - o).abs();
            let q = (st.d - m.entry - t).max(0.0).min((across - m.bend).max(0.0));
            let corners = [[p.d, o], [t, o], [t, st.b - sign * q], [t + q, st.b], [st.d, st.b]];
            route::round(&corners, m.bend, &mut map.points);
        }
        map.stations[s].route = (start, map.points.len() as u32);
    }
}
