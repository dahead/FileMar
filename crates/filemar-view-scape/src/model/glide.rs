//! A scene gliding into a new layout (the FSN view's prune and unprune): every platform with its boxes starts where
//! it stood in the old scene and glides into its new place, the wires stretching along with their ends; a platform
//! the old scene did not have grows out of the ground in its place. Each frame writes the positions into the scene
//! itself, so culling, picking, labels and painting need to know nothing of it; the end restores the exact layout.

use super::math::{Aabb, Vec3};
use super::scene::{Link, Owner, Scene, Stub};
use std::collections::HashMap;

pub(crate) struct Glide {
    start: f64,
    duration: f32,
    /// The new layout: blocks, group bounds, links and stubs as built.
    blocks: Vec<Aabb>,
    bounds: Vec<Aabb>,
    links: Vec<Link>,
    stubs: Vec<Stub>,
    /// Per group: where it stood before relative to its new place, and whether it is new (it grows).
    offsets: Vec<(Vec3, bool)>,
    /// Per link: the offsets of its two ends.
    link_offsets: Vec<(Vec3, Vec3)>,
}

impl Glide {
    /// The glide from `old` into `new` starting at `start` and lasting `duration` seconds (`None`: nothing to
    /// glide, or no time for it).
    pub(crate) fn new(old: &Scene, new: &Scene, start: f64, duration: f32) -> Option<Glide> {
        if duration <= 0.0 {
            return None;
        }
        let was: HashMap<Owner, Vec3> =
            old.groups().iter().map(|g| old.blocks()[g.first as usize]).map(|b| (b.owner, b.aabb.min)).collect();
        let offsets: Vec<(Vec3, bool)> = new
            .groups()
            .iter()
            .map(|g| {
                let b = &new.blocks()[g.first as usize];
                was.get(&b.owner).map_or((Vec3::ZERO, true), |&at| (at - b.aabb.min, false))
            })
            .collect();
        let group_offset = |block: u32| {
            let i = new.groups().partition_point(|g| g.end <= block);
            offsets.get(i).map_or(Vec3::ZERO, |o| o.0)
        };
        let mut link_offsets = Vec::with_capacity(new.links().len());
        for (r, road) in new.roads().iter().enumerate() {
            let parent = group_offset(road.parent);
            let members = new.road_members(r as u32);
            for l in new.road_links(r as u32) {
                // A wire ending at a subfolder's front moves with that subfolder at that end.
                let child = members.iter().find(|m| new.way(m).last() == Some(&l.b)).map(|m| group_offset(m.block));
                link_offsets.push((parent, child.unwrap_or(parent)));
            }
        }
        if offsets.iter().all(|o| o.0 == Vec3::ZERO && !o.1) || link_offsets.len() != new.links().len() {
            return None;
        }
        Some(Glide {
            start,
            duration,
            blocks: new.blocks().iter().map(|b| b.aabb).collect(),
            bounds: new.groups().iter().map(|g| g.bounds).collect(),
            links: new.links().to_vec(),
            stubs: new.stubs().to_vec(),
            offsets,
            link_offsets,
        })
    }

    /// Writes the positions at time `now` into `scene` (the one the glide was made for); returns whether it still
    /// moves (once over, the scene has its exact layout again).
    pub(crate) fn apply(&self, scene: &mut Scene, now: f64) -> bool {
        if scene.blocks().len() != self.blocks.len() || scene.groups().len() != self.bounds.len() {
            return false;
        }
        let t = (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0);
        // Ease-out (cubic): things arriving decelerate.
        let k = 1.0 - (1.0 - t).powi(3);
        let left = 1.0 - k;
        let shift = |a: &Aabb, d: Vec3| Aabb { min: a.min + d, max: a.max + d };
        let (blocks, groups, links, stubs) = scene.positions_mut();
        for (gi, g) in groups.iter_mut().enumerate() {
            let (offset, grows) = self.offsets[gi];
            let d = offset * left;
            g.bounds = shift(&self.bounds[gi], d);
            for b in g.first..g.end {
                let mut aabb = shift(&self.blocks[b as usize], d);
                if grows {
                    aabb.max.y = aabb.min.y + (aabb.max.y - aabb.min.y) * k.max(0.02);
                }
                blocks[b as usize].aabb = aabb;
            }
        }
        for ((l, base), (da, db)) in links.iter_mut().zip(&self.links).zip(&self.link_offsets) {
            (l.a, l.b) = (base.a + *da * left, base.b + *db * left);
        }
        for (s, base) in stubs.iter_mut().zip(&self.stubs) {
            let i = groups.partition_point(|g| g.end <= base.platform);
            let d = self.offsets.get(i).map_or(Vec3::ZERO, |o| o.0) * left;
            (s.a, s.b) = (base.a + d, base.b + d);
        }
        t < 1.0
    }
}
