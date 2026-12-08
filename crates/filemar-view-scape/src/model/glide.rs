//! A scene gliding into a new layout (the FSN view's prune and unprune): every platform with its boxes starts where
//! it stood in the old scene and glides into its new place, the wires stretching along with their ends; a platform
//! the old scene did not have grows out of the ground in its place. Each frame writes the positions into the scene
//! itself, so culling, picking, labels and painting need to know nothing of it; the end restores the exact layout.

use super::ids::BlockId;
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
    /// Per group: where it comes from.
    origins: Vec<Origin>,
    /// Per link: the offsets of its two ends.
    link_offsets: Vec<[Vec3; 2]>,
}

/// Where a group of the new layout comes from.
#[derive(Clone, Copy, PartialEq)]
enum Origin {
    /// It stood this far from its new place in the old scene.
    Moved(Vec3),
    /// The old scene did not have it: it grows out of the ground.
    New,
}

impl Origin {
    /// How far from its new place it starts.
    fn offset(self) -> Vec3 {
        match self {
            Origin::Moved(offset) => offset,
            Origin::New => Vec3::ZERO,
        }
    }
}

impl Glide {
    /// The glide from `old` into `new` starting at `start` and lasting `duration` seconds (`None`: nothing to
    /// glide, or no time for it).
    pub(crate) fn new(old: &Scene, new: &Scene, start: f64, duration: f32) -> Option<Glide> {
        if duration <= 0.0 {
            return None;
        }
        let was: HashMap<Owner, Vec3> =
            old.groups().iter().map(|g| &old[g.platform]).map(|b| (b.owner, b.aabb.min)).collect();
        let origins: Vec<Origin> = new
            .groups()
            .iter()
            .map(|g| {
                let b = &new[g.platform];
                was.get(&b.owner).map_or(Origin::New, |&at| Origin::Moved(at - b.aabb.min))
            })
            .collect();
        let group_offset = |block: BlockId| origins.get(new.group_index(block)).map_or(Vec3::ZERO, |o| o.offset());
        let mut link_offsets = Vec::with_capacity(new.links().len());
        for r in new.road_ids() {
            let parent = group_offset(new[r].parent);
            let members = new.road_members(r);
            for l in new.road_links(r) {
                // A wire ending at a subfolder's front moves with that subfolder at that end.
                let child = members.iter().find(|m| new.way(m).last() == Some(&l.b)).map(|m| group_offset(m.block));
                link_offsets.push([parent, child.unwrap_or(parent)]);
            }
        }
        if origins.iter().all(|&o| o == Origin::Moved(Vec3::ZERO)) || link_offsets.len() != new.links().len() {
            return None;
        }
        Some(Glide {
            start,
            duration,
            blocks: new.blocks().iter().map(|b| b.aabb).collect(),
            bounds: new.groups().iter().map(|g| g.bounds).collect(),
            links: new.links().to_vec(),
            stubs: new.stubs().to_vec(),
            origins,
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
            let origin = self.origins[gi];
            let d = origin.offset() * left;
            g.bounds = shift(&self.bounds[gi], d);
            for b in g.blocks() {
                let mut aabb = shift(&self.blocks[b.index()], d);
                if origin == Origin::New {
                    aabb.max.y = aabb.min.y + (aabb.max.y - aabb.min.y) * k.max(0.02);
                }
                blocks[b.index()].aabb = aabb;
            }
        }
        for ((l, base), [da, db]) in links.iter_mut().zip(&self.links).zip(&self.link_offsets) {
            (l.a, l.b) = (base.a + *da * left, base.b + *db * left);
        }
        for (s, base) in stubs.iter_mut().zip(&self.stubs) {
            let i = groups.partition_point(|g| g.end <= base.platform);
            let d = self.origins.get(i).map_or(Vec3::ZERO, |o| o.offset()) * left;
            (s.a, s.b) = (base.a + d, base.b + d);
        }
        t < 1.0
    }
}
