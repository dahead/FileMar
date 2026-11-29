//! The map moving between two layouts of one tree: when "YOU" moves (the map then shows another way), a station
//! unfolds or folds or the tree changes under the map, every station glides from where it stood to its new place (a
//! new one grows out of the nearest folder above it that stood on the old map), a station the new map leaves out
//! shrinks away where it stood, and "YOU" travels along the lines from its old station to the new one, up to the
//! folder both lie below and down again. Ease-out over `theme::metro::TRAVEL`; reduced motion jumps to the end.
//! Nothing moves while idle.

use super::super::geom::V2;
use super::Metro;
use filemar_scenes::metro::Map;
use filemar_scenes::scape::{NONE, Tree};

/// A point of the way "YOU" travels: a station of the new map, or the place (layout coordinates) of a folder the
/// new map leaves out.
#[derive(Clone, Copy)]
enum Waypoint {
    Station(u32),
    Gone(f32, f32),
}

/// A station of the old map the new one leaves out, shrinking away where it stood: its place, line and the station
/// its line comes from.
pub(super) struct Ghost {
    pub(crate) d: f32,
    pub(crate) b: f32,
    pub(crate) line: u32,
    from: Waypoint,
}

pub(super) struct Glide {
    /// Where each station of the new map starts (layout coordinates), and whether it is new (it grows).
    from: Vec<(f32, f32)>,
    grows: Vec<bool>,
    pub(crate) ghosts: Vec<Ghost>,
    /// The way of "YOU" from its old station to the new one (empty: it did not move).
    way: Vec<Waypoint>,
    start: f64,
    duration: f32,
}

impl Glide {
    /// The change from `old` to `new` (both laid out for `tree`), "YOU" moving from node `was_here` to `here`;
    /// `None` without anything to show (no old map, or no time for it).
    pub(super) fn between(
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
        let n = tree.nodes().len();
        let mut was: Vec<Option<(f32, f32)>> = vec![None; n];
        for st in old.stations.iter().filter(|st| (st.node as usize) < n) {
            was[st.node as usize] = Some((st.d, st.b));
        }
        let parent = |node: u32| tree.nodes()[node as usize].parent;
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
        let grows = new.stations.iter().map(|st| was.get(st.node as usize).is_none_or(Option::is_none)).collect();
        // The station of each node on the new map.
        let mut now = vec![NONE; n];
        for (s, st) in new.stations.iter().enumerate().filter(|(_, st)| (st.node as usize) < n) {
            now[st.node as usize] = s as u32;
        }
        let on_new = |node: u32| now.get(node as usize).copied().filter(|&s| s != NONE);
        let ghosts = old
            .stations
            .iter()
            .filter(|st| st.parent != NONE && on_new(st.node).is_none())
            .map(|st| {
                let p = old.stations[st.parent as usize];
                let from = on_new(p.node).map_or(Waypoint::Gone(p.d, p.b), Waypoint::Station);
                Ghost { d: st.d, b: st.b, line: st.line, from }
            })
            .collect();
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
                    match (on_new(node), was[node as usize]) {
                        (Some(s), _) => way.push(Waypoint::Station(s)),
                        (None, Some((d, b))) => way.push(Waypoint::Gone(d, b)),
                        (None, None) => {}
                    }
                }
            }
        }
        Some(Glide { from, grows, ghosts, way, start, duration })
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

impl Metro {
    /// Brings the change's progress to `now`; returns whether it still moves.
    pub(super) fn glide_to(&mut self, now: f64) -> bool {
        let Some(g) = &self.travel.glide else {
            self.travel.t = 1.0;
            return false;
        };
        self.travel.t = g.progress(now);
        if self.travel.t >= 1.0 {
            self.travel.glide = None;
        }
        self.travel.glide.is_some()
    }

    /// Whether "YOU" is on its way to its station.
    pub(super) fn travelling(&self) -> bool {
        self.travel.glide.as_ref().is_some_and(|g| g.way.len() >= 2) && self.travel.t < 1.0
    }

    /// Layout point of station `s` in this frame.
    pub(super) fn spot(&self, s: u32) -> (f32, f32) {
        let st = self.plan.map().stations[s as usize];
        match &self.travel.glide {
            Some(g) if self.travel.t < 1.0 => {
                let (d, b) = g.from[s as usize];
                (d + (st.d - d) * self.travel.t, b + (st.b - b) * self.travel.t)
            }
            _ => (st.d, st.b),
        }
    }

    /// The size of station `s` in this frame as a share of its full size (a new one grows).
    pub(super) fn growth(&self, s: u32) -> f32 {
        match &self.travel.glide {
            Some(g) if self.travel.t < 1.0 && g.grows.get(s as usize).copied().unwrap_or(false) => self.travel.t,
            _ => 1.0,
        }
    }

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
            Waypoint::Gone(d, b) => self.at(d, b),
        }
    }

    /// Where "YOU" stands on screen in this frame: on its way, else at its station.
    pub(super) fn you_screen(&self) -> Option<V2> {
        let here = self.plan.here()?;
        let Some(g) = self.travel.glide.as_ref().filter(|_| self.travelling()) else {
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
