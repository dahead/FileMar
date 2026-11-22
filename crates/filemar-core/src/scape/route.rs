//! Ways along the landscape's roads: from a folder's platform to one of its subfolders' platforms (a leg: the way
//! its layout stored for it), and from the shown folder down to any platform (its legs one after another). The lit
//! trail draws legs, items moving into a folder glide along routes.

use super::math::Vec3;
use super::scene::Scene;

/// Legs followed at most (deeper is not placed anyway).
const MAX_LEGS: usize = 16;

impl Scene {
    /// The road platform `block` is a subfolder along, and the way to it from its folder's platform (on the ground,
    /// first point at the folder's platform, last at the front edge of `block`).
    pub fn leg(&self, block: u32) -> Option<(u32, Vec<Vec3>)> {
        let (road, member) = (0..self.roads.len() as u32).find_map(|r| {
            let members = self.road_members(r);
            members.binary_search_by_key(&block, |m| m.block).ok().map(|i| (r, members[i]))
        })?;
        let (a, b) = member.way;
        Some((road, self.ways[a as usize..b as usize].to_vec()))
    }

    /// The way from the shown folder's platform to platform `block` below it, leg by leg (`None`: not below it).
    pub fn route(&self, block: u32) -> Option<Vec<Vec3>> {
        let mut legs = Vec::new();
        let mut b = block;
        while b != 0 {
            if legs.len() == MAX_LEGS {
                return None;
            }
            let (road, points) = self.leg(b)?;
            legs.push(points);
            b = self.roads[road as usize].parent;
        }
        Some(legs.into_iter().rev().flatten().collect())
    }
}
