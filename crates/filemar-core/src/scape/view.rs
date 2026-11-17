//! What one frame of the landscape draws and where the camera goes: the visible blocks in painting order
//! (platforms, then blocks, each back to front: the painter's algorithm, there is no depth buffer), the overview
//! pose and the pose that looks at one block.

use super::camera::Camera;
use super::math::vec3;
use super::project::Projector;
use super::scene::{Owner, PLATFORM_HEIGHT, Scene};

/// The blocks of `scene` that may be visible within `max_dist`, nearest `budget` at most, in painting order, into
/// `out` as (block, distance) (cleared first; a buffer kept across frames, so a frame allocates nothing).
pub fn visible(scene: &Scene, pr: &Projector, max_dist: f32, budget: usize, out: &mut Vec<(u32, f32)>) {
    out.clear();
    let eye = pr.eye();
    for g in &scene.groups {
        if g.bounds.center().distance(eye) - g.bounds.radius() > max_dist || !pr.may_see(&g.bounds) {
            continue;
        }
        for b in g.first..g.end {
            let aabb = &scene.blocks[b as usize].aabb;
            let dist = aabb.center().distance(eye);
            if dist - aabb.radius() <= max_dist && pr.may_see(aabb) {
                out.push((b, dist));
            }
        }
    }
    if out.len() > budget {
        out.select_nth_unstable_by(budget, |a, b| a.1.total_cmp(&b.1));
        out.truncate(budget);
    }
    let platform = |b: u32| scene.blocks[b as usize].is_platform();
    out.sort_unstable_by(|a, b| platform(b.0).cmp(&platform(a.0)).then(b.1.total_cmp(&a.1)));
}

/// Farthest the overview steps back (a folder with hundreds of subfolders is seen from its front part).
const MAX_OVERVIEW_DISTANCE: f32 = 150.0;

/// The camera in front of the shown folder's platform, looking down at it and at its subfolders' platforms.
pub fn overview(scene: &Scene) -> Camera {
    let Some(root) = scene.blocks.first() else {
        return Camera { pos: vec3(0.0, 9.0, 14.0), yaw: 0.0, pitch: -0.45 };
    };
    let first_level = scene.blocks.iter().filter(|b| b.is_platform() && matches!(b.owner, Owner::Row(_)));
    let bounds = first_level.fold(root.aabb, |acc, b| acc.union(&b.aabb));
    let (lo, hi) = (bounds.min, bounds.max);
    let (w, d) = (hi.x - lo.x, hi.z - lo.z);
    let dist = (6.0 + (w * 0.65).max(d * 0.9)).clamp(14.0, MAX_OVERVIEW_DISTANCE);
    let height = PLATFORM_HEIGHT + dist * 0.75;
    let near = root.aabb.max.z;
    let center_z = (near + (near - dist).max(lo.z)) * 0.5;
    let pos = vec3((root.aabb.min.x + root.aabb.max.x) * 0.5, height, near + dist * 0.55);
    let pitch = -(height / (pos.z - center_z)).atan();
    Camera { pos, yaw: 0.0, pitch }
}

/// The camera looking at block `block`: a platform from above its front edge, a file from close by.
pub fn focus(scene: &Scene, block: u32) -> Camera {
    let b = &scene.blocks[block as usize];
    let (lo, hi) = (b.aabb.min, b.aabb.max);
    let cx = (lo.x + hi.x) * 0.5;
    if b.is_platform() {
        let size = (hi.x - lo.x).max(hi.z - lo.z);
        Camera { pos: vec3(cx, 4.0 + size * 0.5, hi.z + 5.0 + size * 0.45), yaw: 0.0, pitch: -0.55 }
    } else {
        Camera { pos: vec3(cx, hi.y + 2.0, hi.z + 4.5), yaw: 0.0, pitch: -0.38 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scape::scene::RootEntry;

    fn scene() -> Scene {
        let entries = [
            RootEntry { name: "src", size: 0, folder: true },
            RootEntry { name: "a.rs", size: 1000, folder: false },
            RootEntry { name: "b.txt", size: 10, folder: false },
        ];
        Scene::build(&entries[..], None)
    }

    fn painted(s: &Scene, cam: &Camera) -> Vec<(u32, f32)> {
        let pr = Projector::new(cam, [0.0, 0.0], [800.0, 600.0]);
        let mut out = Vec::new();
        visible(s, &pr, 500.0, 100, &mut out);
        out
    }

    #[test]
    fn overview_sees_every_block() {
        let s = scene();
        assert_eq!(painted(&s, &overview(&s)).len(), s.blocks.len());
    }

    #[test]
    fn platforms_are_painted_before_files() {
        let s = scene();
        let order: Vec<bool> =
            painted(&s, &overview(&s)).iter().map(|v| s.blocks[v.0 as usize].is_platform()).collect();
        assert_eq!(order, [true, true, false, false]);
    }

    #[test]
    fn budget_keeps_the_nearest() {
        let s = scene();
        let pr = Projector::new(&overview(&s), [0.0, 0.0], [800.0, 600.0]);
        let mut out = Vec::new();
        visible(&s, &pr, 500.0, 2, &mut out);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn nothing_behind_the_camera_is_painted() {
        let s = scene();
        let cam = Camera { pos: vec3(0.0, 2.0, 50.0), yaw: std::f32::consts::PI, pitch: 0.0 };
        assert!(painted(&s, &cam).is_empty());
    }

    #[test]
    fn focus_looks_at_the_block() {
        let s = scene();
        let b = s.block_of(Owner::Row(1)).unwrap();
        let cam = focus(&s, b);
        let pr = Projector::new(&cam, [0.0, 0.0], [800.0, 600.0]);
        let p = pr.point(s.blocks[b as usize].aabb.center()).unwrap();
        assert!((0.0..800.0).contains(&p[0]) && (0.0..600.0).contains(&p[1]));
    }
}
