//! What one frame of the landscape draws and where the camera goes: the visible blocks in painting order
//! (platforms, then blocks, each back to front: the painter's algorithm, there is no depth buffer), the overview
//! pose, the poses that look at one block or one road, and the road (or the FSN view's wire) under the pointer.

use super::camera::{Camera, FOV_Y, MAX_PITCH, MIN_EYE_HEIGHT};
use super::ids::{BlockId, MemberIx, RoadId};
use super::math::{Aabb, Vec3, vec3};
use super::project::{P2, Projector};
use super::scene::{Owner, PLATFORM_HEIGHT, Scene};

/// The blocks of `scene` that may be visible within `max_dist`, nearest `budget` at most, in painting order, into
/// `out` (cleared first; a buffer kept across frames, so a frame allocates nothing).
pub(crate) fn visible(scene: &Scene, pr: &Projector, max_dist: f32, budget: usize, out: &mut Vec<Seen<BlockId>>) {
    out.clear();
    let eye = pr.eye();
    for g in scene.groups() {
        if g.bounds.center().distance(eye) - g.bounds.radius() > max_dist || !pr.may_see(&g.bounds) {
            continue;
        }
        for b in g.blocks() {
            let aabb = &scene[b].aabb;
            let dist = aabb.center().distance(eye);
            if dist - aabb.radius() <= max_dist && pr.may_see(aabb) {
                out.push(Seen { what: b, dist });
            }
        }
    }
    if out.len() > budget {
        out.select_nth_unstable_by(budget, |a, b| a.dist.total_cmp(&b.dist));
        out.truncate(budget);
    }
    let platform = |b: BlockId| scene[b].is_platform();
    out.sort_unstable_by(|a, b| platform(b.what).cmp(&platform(a.what)).then(b.dist.total_cmp(&a.dist)));
}

/// Something a frame draws and how far from the eye it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen<T> {
    pub what: T,
    pub dist: f32,
}

impl<T> Seen<T> {
    /// Keeps the nearest `most` of `seen`, farthest first (the painting order).
    pub(crate) fn nearest(seen: &mut Vec<Seen<T>>, most: usize) {
        if seen.len() > most {
            seen.select_nth_unstable_by(most, |a, b| a.dist.total_cmp(&b.dist));
            seen.truncate(most);
        }
        seen.sort_unstable_by(|a, b| b.dist.total_cmp(&a.dist));
    }
}

/// Farthest the overview steps back (a folder with hundreds of subfolders is seen from its front part).
const MAX_OVERVIEW_DISTANCE: f32 = 150.0;

/// The camera in front of the shown folder's platform, looking down at it and at its subfolders' platforms.
pub(crate) fn overview(scene: &Scene) -> Camera {
    let Some(root) = scene.root() else {
        return Camera { pos: vec3(0.0, 9.0, 14.0), yaw: 0.0, pitch: -0.45 };
    };
    let first_level = scene.blocks().iter().filter(|b| b.is_platform() && matches!(b.owner, Owner::Row(_)));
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

/// How far the FSN overview looks down (radians).
const FSN_PITCH: f32 = 0.45;

/// The FSN view's overview in a view `aspect` times as wide as high: the camera above and in front of the shown
/// folder, looking down the tree towards the horizon, from high enough that the shown folder and its children's
/// rows fit the view's width, with the shown folder's front edge at the bottom of the view.
pub(crate) fn fsn_overview(scene: &Scene, aspect: f32) -> Camera {
    let Some(root) = scene.root() else { return overview(scene) };
    let first_level = scene.blocks().iter().filter(|b| b.is_platform() && matches!(b.owner, Owner::Row(_)));
    let bounds = first_level.fold(root.aabb, |acc, b| acc.union(&b.aabb));
    let (lo, hi) = (root.aabb.min, root.aabb.max);
    let (sp, cp) = FSN_PITCH.sin_cos();
    // The lowest ray of the view leaves the camera this steeply.
    let bottom = (FSN_PITCH + FOV_Y / 2.0).tan();
    let half_x = (FOV_Y / 2.0).tan() * aspect.max(0.5);
    // At the root's back edge the view is as wide as twice `half_x` times the depth there (along the view).
    let width = (bounds.max.x - bounds.min.x).max(hi.x - lo.x) * 1.1;
    let height = ((width / (2.0 * half_x) - (hi.z - lo.z) * cp) / (cp / bottom + sp)).clamp(8.0, MAX_OVERVIEW_DISTANCE);
    let pos = vec3((bounds.min.x + bounds.max.x) * 0.5, height, hi.z + height / bottom);
    Camera { pos, yaw: 0.0, pitch: -FSN_PITCH }
}

/// The camera high above the shown folder, looking straight down at it and its subfolders with their contents
/// like at a map (the bird's-eye view), from high enough to see all of them (up to the overview's limit).
pub(crate) fn birds_eye(scene: &Scene) -> Camera {
    let Some(root) = scene.root() else { return overview(scene) };
    let first_level = |g: &&super::scene::Group| matches!(scene[g.platform].owner, Owner::Root | Owner::Row(_));
    let bounds = scene.groups().iter().filter(first_level).fold(root.aabb, |acc, g| acc.union(&g.bounds));
    let (lo, hi) = (bounds.min, bounds.max);
    let (w, d) = (hi.x - lo.x, hi.z - lo.z);
    // The view is wider than high: the depth decides more often than the width.
    let height = (6.0 + (d * 1.0).max(w * 0.7)).clamp(20.0, MAX_OVERVIEW_DISTANCE);
    let pitch = -MAX_PITCH;
    let center = bounds.center();
    // At the steepest pitch the view's middle still lies a little ahead of the camera.
    let z = center.z + height / (-pitch).tan();
    Camera { pos: vec3(center.x, height, z), yaw: 0.0, pitch }
}

/// The camera looking at block `block`: a platform from above its front edge, a file from close by.
pub(crate) fn focus(scene: &Scene, block: BlockId) -> Camera {
    let b = &scene[block];
    let (lo, hi) = (b.aabb.min, b.aabb.max);
    let cx = (lo.x + hi.x) * 0.5;
    if b.is_platform() {
        let size = (hi.x - lo.x).max(hi.z - lo.z);
        Camera { pos: vec3(cx, 4.0 + size * 0.5, hi.z + 5.0 + size * 0.45), yaw: 0.0, pitch: -0.55 }
    } else {
        Camera { pos: vec3(cx, hi.y + 2.0, hi.z + 4.5), yaw: 0.0, pitch: -0.38 }
    }
}

/// How far the FSN view's camera stays from a box it flies to, and from a platform (plus its size).
const FSN_BOX_DISTANCE: f32 = 7.0;
const FSN_PLATFORM_DISTANCE: f32 = 6.0;

/// The FSN view's "select and zoom in" from the camera `from`: the camera looking the same way at block `block` in
/// the middle of the view (the view does not turn), a platform's top from far enough to see all of it, a box from
/// close by.
pub(crate) fn fsn_focus(scene: &Scene, block: BlockId, from: &Camera) -> Camera {
    let b = &scene[block];
    let (lo, hi) = (b.aabb.min, b.aabb.max);
    let (target, dist) = if b.is_platform() {
        let size = (hi.x - lo.x).max(hi.z - lo.z);
        let top = vec3((lo.x + hi.x) * 0.5, hi.y, (lo.z + hi.z) * 0.5);
        (top, (FSN_PLATFORM_DISTANCE + size * 1.1).min(MAX_OVERVIEW_DISTANCE))
    } else {
        (b.aabb.center(), FSN_BOX_DISTANCE)
    };
    let mut pos = target - from.forward() * dist;
    pos.y = pos.y.max(MIN_EYE_HEIGHT);
    Camera { pos, ..*from }
}

/// The camera `from` moved on its level, looking the same way, so that it looks at ground point `point` (looking
/// level or up: standing a platform's viewing distance in front of it).
pub(crate) fn fsn_look_at(point: Vec3, from: &Camera) -> Camera {
    let f = from.forward();
    let ahead = if f.y < -0.05 { f * (from.pos.y / -f.y) } else { from.flat_forward() * FSN_PLATFORM_DISTANCE };
    Camera { pos: vec3(point.x - ahead.x, from.pos.y, point.z - ahead.z), ..*from }
}

/// The camera looking down at road `road` with it and its subfolders' platforms in the middle of the view.
pub(crate) fn road(scene: &Scene, road: RoadId) -> Camera {
    frame(&scene.road_bounds(road))
}

/// The camera in front of `b`, looking down at its center from far enough to see all of it (up to the overview's
/// limit).
fn frame(b: &Aabb) -> Camera {
    let (lo, hi) = (b.min, b.max);
    let (w, d) = (hi.x - lo.x, hi.z - lo.z);
    let dist = (4.0 + (w * 0.6).max(d * 0.9)).clamp(10.0, MAX_OVERVIEW_DISTANCE);
    let height = PLATFORM_HEIGHT + dist * 0.75;
    let center = b.center();
    let pos = vec3(center.x, height, hi.z + dist * 0.45);
    let pitch = -(height / (pos.z - center.z)).atan();
    Camera { pos, yaw: 0.0, pitch }
}

/// The road with a line within `max_px` pixels of the screen point `p` (the nearest on the screen), leaving out
/// lines farther than `max_dist` from the eye.
pub(crate) fn pick_road(scene: &Scene, pr: &Projector, p: P2, max_px: f32, max_dist: f32) -> Option<RoadId> {
    let eye = pr.eye();
    let mut best = (max_px, None);
    for l in scene.links() {
        if eye.distance_to_segment(l.a, l.b) > max_dist {
            continue;
        }
        if let Some((a, b)) = pr.segment(l.a, l.b) {
            let d = distance_to_segment_2d(p, a, b);
            if d <= best.0 {
                best = (d, Some(l.road));
            }
        }
    }
    best.1
}

/// The FSN view's wire under the screen point `p`: of the road with a line within `max_px` pixels of it, the member
/// whose way passes nearest `p` (on a shared stretch the first one).
pub(crate) fn pick_way(scene: &Scene, pr: &Projector, p: P2, max_px: f32, max_dist: f32) -> Option<MemberIx> {
    let road = pick_road(scene, pr, p, max_px, max_dist)?;
    let mut best = (f32::INFINITY, None);
    for i in scene.road_member_ids(road) {
        for w in scene.way(&scene[i]).windows(2) {
            if let Some((a, b)) = pr.segment(w[0], w[1]) {
                let d = distance_to_segment_2d(p, a, b);
                if d < best.0 {
                    best = (d, Some(i));
                }
            }
        }
    }
    best.1
}

fn distance_to_segment_2d(p: P2, a: P2, b: P2) -> f32 {
    let (abx, aby) = (b[0] - a[0], b[1] - a[1]);
    let len2 = abx * abx + aby * aby;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let (dx, dy) = (p[0] - (a[0] + abx * t), p[1] - (a[1] + aby * t));
    (dx * dx + dy * dy).sqrt()
}
