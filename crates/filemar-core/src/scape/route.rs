//! Ways along the landscape's roads: from a folder's platform to one of its subfolders' platforms (a leg: the stub
//! out of the folder, along the lanes and the spine, the subfolder's stub), and from the shown folder down to any
//! platform (its legs one after another). The lit trail draws legs, items moving into a folder glide along routes.

use super::math::{Vec3, vec3};
use super::scene::{LINK_Y, Scene};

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
        let start = self.road_links(road).first()?;
        let (from, lane0) = (start.a, start.b.z);
        let front = self.blocks[block as usize].aabb.max.z;
        // A member's sign stands halfway between its lane and its platform's front.
        let lane = 2.0 * member.sign.z - front;
        let x = member.sign.x;
        let mut points = vec![from, vec3(from.x, LINK_Y, lane0)];
        let spine = self.roads[road as usize].spine;
        if (lane - lane0).abs() > 0.01 && !spine.is_nan() {
            points.push(vec3(spine, LINK_Y, lane0));
            points.push(vec3(spine, LINK_Y, lane));
        }
        points.push(vec3(x, LINK_Y, lane));
        points.push(vec3(x, LINK_Y, front));
        Some((road, points))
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
