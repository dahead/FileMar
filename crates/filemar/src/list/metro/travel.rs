//! The map moving between two layouts of one tree: when "YOU" moves (the map then shows another way) or a station
//! unfolds or folds, every station glides from where it stood to its new place (a new one out of the nearest folder
//! above it that stood on the old map), and "YOU" travels along the lines from its old station to the new one,
//! up to the folder both lie below and down again. Ease-out over `theme::metro::TRAVEL`; reduced motion jumps to
//! the end. Nothing moves while idle.

use super::super::geom::V2;
use super::Metro;
use filemar_core::metro::Map;
use filemar_core::scape::scan::{NONE, Tree};

/// A point of the way "YOU" travels: a station of the new map, or the place (layout coordinates) of a folder the
/// new map leaves out.
#[derive(Clone, Copy)]
enum Waypoint {
    Station(u32),
    Gone(f32, f32),
}

pub(super) struct Glide {
    /// Where each station of the new map starts (layout coordinates).
    from: Vec<(f32, f32)>,
    /// The way of "YOU" from its old station to the new one (empty: it did not move).
    way: Vec<Waypoint>,
    start: f64,
    duration: f32,
}

impl Glide {
    /// The change from `old` to `new` (both laid out for `tree`), "YOU" moving from node `was_here` to `here`;
    /// `None` without anything to show (no old map, or no time for it).
    pub fn between(
        old: &Map,
        new: &Map,
        tree: &Tree,
        here: (Option<u32>, Option<u32>),
        start: f64,
        duration: f32,
    ) -> Option<Glide> {
        if duration <= 0.0 || old.stations.is_empty() {
            return None;
        }
        let n = tree.nodes.len();
        let mut was: Vec<Option<(f32, f32)>> = vec![None; n];
        for st in old.stations.iter().filter(|st| (st.node as usize) < n) {
            was[st.node as usize] = Some((st.d, st.b));
        }
        let parent = |node: u32| tree.nodes[node as usize].parent;
        let place = |mut node: u32| {
            while node != NONE && (node as usize) < n {
                if let Some(p) = was[node as usize] {
                    return Some(p);
                }
                node = parent(node);
            }
            None
        };
        let from = new.stations.iter().map(|st| place(st.node).unwrap_or((st.d, st.b))).collect();
        let mut way = Vec::new();
        if let (Some(a), Some(b)) = here
            && a != b
            && (a as usize) < n
            && (b as usize) < n
        {
            let chain = |mut node: u32| {
                let mut nodes = Vec::new();
                while node != NONE {
                    nodes.push(node);
                    node = parent(node);
                }
                nodes
            };
            let (up, down) = (chain(a), chain(b));
            // Up to the first folder both lie below, then down to the new station.
            if let Some((i, k)) =
                up.iter().enumerate().find_map(|(i, x)| down.iter().position(|y| y == x).map(|k| (i, k)))
            {
                for &node in up[..=i].iter().chain(down[..k].iter().rev()) {
                    match (new.station_of(node), was[node as usize]) {
                        (Some(s), _) => way.push(Waypoint::Station(s)),
                        (None, Some((d, b))) => way.push(Waypoint::Gone(d, b)),
                        (None, None) => {}
                    }
                }
            }
        }
        Some(Glide { from, way, start, duration })
    }

    /// The eased progress at `now` (1: done).
    pub fn progress(&self, now: f64) -> f32 {
        let t = (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }
}

impl Metro {
    /// Brings the change's progress to `now`; returns whether it still moves.
    pub(super) fn glide_to(&mut self, now: f64) -> bool {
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

    /// Layout point of station `s` in this frame.
    pub(super) fn spot(&self, s: u32) -> (f32, f32) {
        let st = &self.map.stations[s as usize];
        match &self.glide {
            Some(g) if self.t < 1.0 => {
                let (d, b) = g.from[s as usize];
                (d + (st.d - d) * self.t, b + (st.b - b) * self.t)
            }
            _ => (st.d, st.b),
        }
    }

    /// Where "YOU" stands on screen in this frame: on its way, else at its station.
    pub(super) fn you_screen(&self) -> Option<V2> {
        let here = self.here?;
        let Some(g) = self.glide.as_ref().filter(|_| self.travelling()) else { return Some(self.station_screen(here)) };
        let point = |w: &Waypoint| match *w {
            Waypoint::Station(s) => self.station_screen(s),
            Waypoint::Gone(d, b) => self.at(d, b),
        };
        let length = |a: V2, b: V2| ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        let total: f32 = g.way.windows(2).map(|w| length(point(&w[0]), point(&w[1]))).sum();
        let mut left = total * self.t;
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
