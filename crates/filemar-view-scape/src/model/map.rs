//! The FSN view's overview map, UI-free (the original's overview window): the scene seen from straight above, its
//! far end at the top, fitted into a panel of a few hundred pixels. [`MapFrame`] turns ground points into map
//! pixels and back, [`platform_at`] finds the platform under a map point.

use super::ids::BlockId;
use super::math::{Vec3, vec3};
use super::scene::Scene;

/// How the ground maps onto the panel: pixels per world unit and the panel's size (pixels), the scene centered in
/// it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MapFrame {
    /// The ground point at the panel's top left corner.
    origin: [f32; 2],
    scale: f32,
    size: [f32; 2],
}

impl MapFrame {
    /// The frame showing all of `scene`'s folders with the longer side `max` pixels long and the shorter at least
    /// `min_side` (`None`: an empty scene).
    pub(crate) fn fit(scene: &Scene, max: f32, min_side: f32) -> Option<MapFrame> {
        let mut groups = scene.groups().iter();
        let first = groups.next()?.bounds;
        let b = groups.fold(first, |acc, g| acc.union(&g.bounds));
        let (w, d) = ((b.max.x - b.min.x).max(1.0), (b.max.z - b.min.z).max(1.0));
        let scale = max / w.max(d);
        let size = [(w * scale).max(min_side), (d * scale).max(min_side)];
        // A narrow scene is centered on the shorter side.
        let origin = [b.min.x - (size[0] / scale - w) / 2.0, b.min.z - (size[1] / scale - d) / 2.0];
        Some(MapFrame { origin, scale, size })
    }

    /// Width and height of the map.
    pub(crate) fn size(&self) -> [f32; 2] {
        self.size
    }

    /// Pixels per world unit.
    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }

    /// Where ground point `p` lies on the panel (pixels from its top left corner).
    pub(crate) fn to_map(self, p: Vec3) -> [f32; 2] {
        [(p.x - self.origin[0]) * self.scale, (p.z - self.origin[1]) * self.scale]
    }

    /// The ground point under panel point `m`.
    pub(crate) fn to_ground(self, m: [f32; 2]) -> Vec3 {
        vec3(self.origin[0] + m[0] / self.scale, 0.0, self.origin[1] + m[1] / self.scale)
    }
}

/// The platform whose footprint holds ground point `p` or lies within `slack` world units of it, the nearest one
/// (the smallest footprint among several holding it).
pub(crate) fn platform_at(scene: &Scene, p: Vec3, slack: f32) -> Option<BlockId> {
    let mut best = (f32::INFINITY, f32::INFINITY, None);
    for g in scene.groups() {
        let a = &scene[g.platform].aabb;
        let dx = (a.min.x - p.x).max(p.x - a.max.x).max(0.0);
        let dz = (a.min.z - p.z).max(p.z - a.max.z).max(0.0);
        let dist = dx.max(dz);
        let area = (a.max.x - a.min.x) * (a.max.z - a.min.z);
        if dist <= slack && (dist, area) < (best.0, best.1) {
            best = (dist, area, Some(g.platform));
        }
    }
    best.2
}
