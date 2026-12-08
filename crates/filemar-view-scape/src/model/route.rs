//! Ways along the landscape's roads: from a folder's platform to one of its subfolders' platforms (a leg: the way
//! its layout stored for it), and from the shown folder down to any platform (its legs one after another). The lit
//! trail draws legs, items moving into a folder glide along routes.

use super::ids::{BlockId, RoadId};
use super::math::Vec3;
use super::scene::Scene;

/// Legs followed at most (deeper is not placed anyway).
const MAX_LEGS: usize = 16;

/// The road platform `block` is a subfolder along, and the way to it from its folder's platform (on the ground,
/// first point at the folder's platform, last at the front edge of `block`).
pub(crate) fn leg(scene: &Scene, block: BlockId) -> Option<Leg> {
    let (road, member) = scene.member_of(block)?;
    Some(Leg { road, way: scene.way(&scene[member]).to_vec() })
}

/// One step along a road, from a folder's platform to a subfolder's.
pub(crate) struct Leg {
    pub road: RoadId,
    pub way: Vec<Vec3>,
}

/// The way from the shown folder's platform to platform `block` below it, leg by leg (`None`: not below it).
pub(crate) fn route(scene: &Scene, block: BlockId) -> Option<Vec<Vec3>> {
    let mut legs = Vec::new();
    let mut b = block;
    while b != BlockId::ROOT {
        if legs.len() == MAX_LEGS {
            return None;
        }
        let leg = leg(scene, b)?;
        legs.push(leg.way);
        b = scene[leg.road].parent;
    }
    Some(legs.into_iter().rev().flatten().collect())
}
