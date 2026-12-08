//! The map moving between two layouts of one tree: when "YOU" moves (the map then shows another way), a station
//! unfolds or folds or the tree changes under the map, every station glides from where it stood to its new place (a
//! new one grows out of the nearest folder above it that stood on the old map), a station the new map leaves out
//! shrinks away where it stood, and "YOU" travels along the lines from its old station to the new one, up to the
//! folder both lie below and down again. Ease-out over `theme::metro::TRAVEL`; reduced motion jumps to the end.
//! Nothing moves while idle.

use super::geo::Geo;
use crate::model::{LineId, Map, MapPoint, StationId};
use filemar_fs::tree::{NodeId, Tree};
use filemar_ui_base::geom::V2;

/// A point of the way "YOU" travels: a station of the new map, or the place of a folder the new map leaves out.
#[derive(Clone, Copy)]
enum Waypoint {
    Station(StationId),
    Gone(MapPoint),
}

/// A station of the old map the new one leaves out, shrinking away where it stood: its place, line and the station
/// its line comes from.
pub(super) struct Ghost {
    pub(crate) at: MapPoint,
    pub(crate) line: Option<LineId>,
    from: Waypoint,
}

/// Where a station of the new map starts, and whether it is new (it grows).
#[derive(Clone, Copy)]
struct StationStart {
    from: MapPoint,
    grows: bool,
}

/// Where "YOU" stood on the old map and where it stands on the new one (tree nodes).
#[derive(Clone, Copy)]
pub(super) struct YouMove {
    pub(super) from: Option<NodeId>,
    pub(super) to: Option<NodeId>,
}

pub(super) struct Glide {
    /// Where each station of the new map starts.
    starts: Vec<StationStart>,
    pub(crate) ghosts: Vec<Ghost>,
    /// The way of "YOU" from its old station to the new one (empty: it did not move).
    way: Vec<Waypoint>,
    start: f64,
    duration: f32,
}

impl Glide {
    /// The change from `old` to `new` (both laid out for `tree`) with "YOU" moving as `you` says; `None` without
    /// anything to show (no old map, or no time for it).
    pub(super) fn between(old: &Map, new: &Map, tree: &Tree, you: YouMove, start: f64, duration: f32) -> Option<Glide> {
        if duration <= 0.0 || old.stations.is_empty() {
            return None;
        }
        let n = tree.nodes().len();
        let mut was: Vec<Option<MapPoint>> = vec![None; n];
        let known = |node: Option<NodeId>| node.filter(|id| id.index() < n);
        for st in &old.stations {
            if let Some(node) = known(st.node) {
                was[node.index()] = Some(st.at);
            }
        }
        // Where the nearest folder at or above `node` stood on the old map.
        let place = |mut node: Option<NodeId>| {
            while let Some(id) = known(node) {
                if let Some(p) = was[id.index()] {
                    return Some(p);
                }
                node = tree[id].parent;
            }
            None
        };
        let stood = |node: Option<NodeId>| known(node).is_some_and(|id| was[id.index()].is_some());
        let starts = new
            .stations
            .iter()
            .map(|st| StationStart { from: place(st.node).unwrap_or(st.at), grows: !stood(st.node) })
            .collect();
        // The station of each node on the new map.
        let mut now: Vec<Option<StationId>> = vec![None; n];
        for (s, st) in new.iter() {
            if let Some(node) = known(st.node) {
                now[node.index()] = Some(s);
            }
        }
        let on_new = |node: Option<NodeId>| node.and_then(|id| now.get(id.index()).copied().flatten());
        let ghosts = old
            .stations
            .iter()
            .filter(|st| on_new(st.node).is_none())
            .filter_map(|st| {
                let p = old[st.parent?];
                let from = on_new(p.node).map_or(Waypoint::Gone(p.at), Waypoint::Station);
                Some(Ghost { at: st.at, line: st.line, from })
            })
            .collect();
        let mut way = Vec::new();
        if let (Some(a), Some(b)) = (known(you.from), known(you.to))
            && a != b
        {
            let chain = |node: NodeId| tree.ancestry(node).collect::<Vec<_>>();
            let (up, down) = (chain(a), chain(b));
            // Up to the first folder both lie below, then down to the new station.
            if let Some((i, k)) =
                up.iter().enumerate().find_map(|(i, x)| down.iter().position(|y| y == x).map(|k| (i, k)))
            {
                for &node in up[..=i].iter().chain(down[..k].iter().rev()) {
                    match (on_new(Some(node)), was[node.index()]) {
                        (Some(s), _) => way.push(Waypoint::Station(s)),
                        (None, Some(p)) => way.push(Waypoint::Gone(p)),
                        (None, None) => {}
                    }
                }
            }
        }
        Some(Glide { starts, ghosts, way, start, duration })
    }

    /// The eased progress at `now` (1: done).
    pub(super) fn progress(&self, now: f64) -> f32 {
        let t = (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }
}

/// The change from the last layout to this one and its eased progress in this frame (1: done), and whether the tree
/// changed under the map (the same anchor read again or changed by the watcher): the next layout then glides from
/// the old one instead of fitting a new map.
pub(super) struct Travel {
    glide: Option<Glide>,
    t: f32,
    carried: bool,
}

impl Default for Travel {
    fn default() -> Self {
        Self { glide: None, t: 0.0, carried: false }
    }
}

impl Travel {
    pub(super) fn set_glide(&mut self, glide: Option<Glide>) {
        self.glide = glide;
    }

    /// Whether the tree changed under the map since the last layout; it is forgotten.
    pub(super) fn take_carried(&mut self) -> bool {
        std::mem::take(&mut self.carried)
    }

    pub(super) fn set_carried(&mut self, carried: bool) {
        self.carried = carried;
    }

    /// Another anchor: no glide, nothing carried.
    pub(super) fn reset(&mut self) {
        (self.glide, self.carried) = (None, false);
    }
}

impl Travel {
    /// Brings the change's progress to `now`; returns whether it still moves.
    pub(super) fn advance(&mut self, now: f64) -> bool {
        let Some(g) = &self.glide else {
            self.t = 1.0;
            return false;
        };
        self.t = g.progress(now);
        if self.t >= 1.0 {
            self.glide = None;
        }
        self.glide.is_some()
    }

    /// Whether "YOU" is on its way to its station.
    pub(super) fn travelling(&self) -> bool {
        self.glide.as_ref().is_some_and(|g| g.way.len() >= 2) && self.t < 1.0
    }

    /// Where station `s` starts in the glide that runs in this frame.
    fn start_of(&self, s: StationId) -> Option<StationStart> {
        self.glide.as_ref().filter(|_| self.t < 1.0)?.starts.get(s.index()).copied()
    }

    /// Layout point of station `s` of `map` in this frame.
    pub(super) fn spot(&self, map: &Map, s: StationId) -> MapPoint {
        let to = map[s].at;
        self.start_of(s).map_or(to, |start| start.from.toward(to, self.t))
    }

    /// The size of station `s` in this frame as a share of its full size (a new one grows).
    pub(super) fn growth(&self, s: StationId) -> f32 {
        if self.start_of(s).is_some_and(|start| start.grows) { self.t } else { 1.0 }
    }
}

impl Geo<'_> {
    /// The shrinking stations of this frame, with the screen point their line comes from and their share of their
    /// full size.
    pub(super) fn ghosts(&self) -> impl Iterator<Item = (&Ghost, V2, f32)> + '_ {
        let ghosts = match &self.travel.glide {
            Some(g) if self.travel.t < 1.0 => g.ghosts.as_slice(),
            _ => &[],
        };
        ghosts.iter().map(|g| (g, self.waypoint(&g.from), 1.0 - self.travel.t))
    }

    fn waypoint(&self, w: &Waypoint) -> V2 {
        match *w {
            Waypoint::Station(s) => self.station_screen(s),
            Waypoint::Gone(p) => self.at(p),
        }
    }

    /// Where "YOU" stands on screen in this frame: on its way, else at its station.
    pub(super) fn you_screen(&self) -> Option<V2> {
        let here = self.plan.here()?;
        let Some(g) = self.travel.glide.as_ref().filter(|_| self.travel.travelling()) else {
            return Some(self.station_screen(here));
        };
        let point = |w: &Waypoint| self.waypoint(w);
        let length = |a: V2, b: V2| ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        let total: f32 = g.way.windows(2).map(|w| length(point(&w[0]), point(&w[1]))).sum();
        let mut left = total * self.travel.t;
        for w in g.way.windows(2) {
            let (a, b) = (point(&w[0]), point(&w[1]));
            let l = length(a, b);
            if left <= l && l > 0.0 {
                return Some(a + (b - a) * (left / l));
            }
            left -= l;
        }
        g.way.last().map(point)
    }
}
