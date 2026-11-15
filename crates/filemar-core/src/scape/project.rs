//! World → screen for the landscape view without matrices: a point goes into view space by three dot products
//! with the camera basis and onto the screen by one division. Faces are clipped against the near plane
//! (Sutherland–Hodgman) into a fixed array, so projecting allocates nothing.

use super::camera::{Camera, FOV_Y, NEAR};
use super::math::{Aabb, Vec3};

/// A screen point (pixels).
pub type P2 = [f32; 2];

/// A convex screen polygon: a quad clipped against one plane (at most five corners) or a box's outline (at most
/// six).
#[derive(Clone, Copy, Debug, Default)]
pub struct Poly {
    pub pts: [P2; 8],
    pub len: usize,
}

impl Poly {
    pub fn points(&self) -> &[P2] {
        &self.pts[..self.len]
    }
}

/// The visible side of a box (its outward direction); the painter shades each side differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    /// +Z (towards the default camera).
    Front,
    Back,
    /// +X.
    Right,
    Left,
}

pub struct Projector {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    /// Pixels per unit at depth 1.
    focal: f32,
    cx: f32,
    cy: f32,
    /// Half the view's tangents (frustum test).
    tan_x: f32,
    tan_y: f32,
}

impl Projector {
    /// The projection of `camera` onto a viewport at `origin` (pixels) of `size`.
    pub fn new(camera: &Camera, origin: P2, size: P2) -> Projector {
        let h = size[1].max(1.0);
        let tan_y = (FOV_Y * 0.5).tan();
        let tan_x = tan_y * size[0] / h;
        Projector {
            eye: camera.pos,
            right: camera.right(),
            up: camera.up(),
            fwd: camera.forward(),
            focal: h * 0.5 / tan_y,
            cx: origin[0] + size[0] * 0.5,
            cy: origin[1] + size[1] * 0.5,
            tan_x,
            tan_y,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.eye
    }

    /// View space: x right, y up, z = depth in front of the eye.
    fn view(&self, p: Vec3) -> Vec3 {
        let d = p - self.eye;
        Vec3 { x: d.dot(self.right), y: d.dot(self.up), z: d.dot(self.fwd) }
    }

    fn screen(&self, v: Vec3) -> P2 {
        let s = self.focal / v.z;
        [self.cx + v.x * s, self.cy - v.y * s]
    }

    /// `p` on the screen, if it lies in front of the near plane.
    pub fn point(&self, p: Vec3) -> Option<P2> {
        let v = self.view(p);
        (v.z > NEAR).then(|| self.screen(v))
    }

    /// The quad `world` clipped to the near plane and projected; `false` when nothing is in front.
    pub fn polygon(&self, world: &[Vec3; 4], out: &mut Poly) -> bool {
        let v = world.map(|p| self.view(p));
        out.len = 0;
        for i in 0..4 {
            let (a, b) = (v[i], v[(i + 1) % 4]);
            let a_in = a.z > NEAR;
            if a_in {
                out.pts[out.len] = self.screen(a);
                out.len += 1;
            }
            if a_in != (b.z > NEAR) {
                let t = (NEAR - a.z) / (b.z - a.z);
                out.pts[out.len] = self.screen(a + (b - a) * t);
                out.len += 1;
            }
        }
        out.len >= 3
    }

    /// The segment `a`–`b` clipped to the near plane and projected.
    pub fn segment(&self, a: Vec3, b: Vec3) -> Option<(P2, P2)> {
        let (mut va, mut vb) = (self.view(a), self.view(b));
        match (va.z > NEAR, vb.z > NEAR) {
            (false, false) => return None,
            (true, false) => vb = va + (vb - va) * ((NEAR - va.z) / (vb.z - va.z)),
            (false, true) => va = vb + (va - vb) * ((NEAR - vb.z) / (va.z - vb.z)),
            (true, true) => {}
        }
        Some((self.screen(va), self.screen(vb)))
    }

    /// Whether the sphere around `b` may be in the view (a cheap test, it may say yes for a box just outside).
    pub fn may_see(&self, b: &Aabb) -> bool {
        let (c, r) = (self.view(b.center()), b.radius());
        c.z + r > NEAR && c.x.abs() <= c.z * self.tan_x + r * 1.5 && c.y.abs() <= c.z * self.tan_y + r * 1.5
    }

    /// Screen size (pixels) of a length `size` seen at distance `dist`.
    pub fn pixels(&self, size: f32, dist: f32) -> f32 {
        size * self.focal / dist.max(NEAR)
    }

    /// The outline of box `b` on the screen (the convex hull of its corners); `false` when a corner lies behind
    /// the near plane (paint its sides then).
    pub fn outline(&self, b: &Aabb, out: &mut Poly) -> bool {
        let (lo, hi) = (b.min, b.max);
        for (i, p) in out.pts.iter_mut().enumerate() {
            let c = Vec3 {
                x: if i & 1 == 0 { lo.x } else { hi.x },
                y: if i & 2 == 0 { lo.y } else { hi.y },
                z: if i & 4 == 0 { lo.z } else { hi.z },
            };
            let v = self.view(c);
            if v.z <= NEAR {
                return false;
            }
            *p = self.screen(v);
        }
        out.len = convex_hull(&mut out.pts);
        out.len >= 3
    }

    /// The world direction (normalized) through the screen point `p`.
    pub fn ray(&self, p: P2) -> Vec3 {
        let x = (p[0] - self.cx) / self.focal;
        let y = (self.cy - p[1]) / self.focal;
        (self.fwd + self.right * x + self.up * y).normalize()
    }
}

/// Sorts `pts` and moves their convex hull (counter-clockwise on screen) to the front; returns its length
/// (Andrew's monotone chain, on the stack).
fn convex_hull(pts: &mut [P2; 8]) -> usize {
    pts.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let cross = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut hull = [[0.0f32; 2]; 16];
    let mut k = 0;
    for &p in pts.iter() {
        while k >= 2 && cross(hull[k - 2], hull[k - 1], p) <= 0.0 {
            k -= 1;
        }
        hull[k] = p;
        k += 1;
    }
    let lower = k + 1;
    for &p in pts.iter().rev().skip(1) {
        while k >= lower && cross(hull[k - 2], hull[k - 1], p) <= 0.0 {
            k -= 1;
        }
        hull[k] = p;
        k += 1;
    }
    let len = (k - 1).min(pts.len());
    pts[..len].copy_from_slice(&hull[..len]);
    len
}

/// Calls `face` with each side of `b` that faces `eye`, as a quad of world corners (at most three sides).
pub fn faces(b: &Aabb, eye: Vec3, mut face: impl FnMut([Vec3; 4], Side)) {
    let (lo, hi) = (b.min, b.max);
    let c = |x: f32, y: f32, z: f32| Vec3 { x, y, z };
    if eye.y > hi.y {
        face([c(lo.x, hi.y, lo.z), c(hi.x, hi.y, lo.z), c(hi.x, hi.y, hi.z), c(lo.x, hi.y, hi.z)], Side::Top);
    }
    if eye.z > hi.z {
        face([c(lo.x, lo.y, hi.z), c(hi.x, lo.y, hi.z), c(hi.x, hi.y, hi.z), c(lo.x, hi.y, hi.z)], Side::Front);
    } else if eye.z < lo.z {
        face([c(lo.x, lo.y, lo.z), c(hi.x, lo.y, lo.z), c(hi.x, hi.y, lo.z), c(lo.x, hi.y, lo.z)], Side::Back);
    }
    if eye.x > hi.x {
        face([c(hi.x, lo.y, lo.z), c(hi.x, lo.y, hi.z), c(hi.x, hi.y, hi.z), c(hi.x, hi.y, lo.z)], Side::Right);
    } else if eye.x < lo.x {
        face([c(lo.x, lo.y, lo.z), c(lo.x, lo.y, hi.z), c(lo.x, hi.y, hi.z), c(lo.x, hi.y, lo.z)], Side::Left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scape::math::vec3;

    fn projector() -> Projector {
        Projector::new(&Camera { pos: vec3(0.0, 0.0, 10.0), yaw: 0.0, pitch: 0.0 }, [0.0, 0.0], [800.0, 600.0])
    }

    #[test]
    fn point_ahead_lands_in_the_center() {
        let p = projector().point(Vec3::ZERO).unwrap();
        assert!((p[0] - 400.0).abs() < 1e-3 && (p[1] - 300.0).abs() < 1e-3);
    }

    #[test]
    fn point_behind_is_not_shown() {
        assert!(projector().point(vec3(0.0, 0.0, 20.0)).is_none());
    }

    #[test]
    fn higher_points_are_higher_on_screen() {
        let pr = projector();
        assert!(pr.point(vec3(0.0, 1.0, 0.0)).unwrap()[1] < 300.0);
    }

    #[test]
    fn quad_crossing_the_near_plane_is_clipped() {
        let quad = [vec3(-1.0, -1.0, 0.0), vec3(1.0, -1.0, 0.0), vec3(1.0, -1.0, 20.0), vec3(-1.0, -1.0, 20.0)];
        let mut out = Poly::default();
        assert!(projector().polygon(&quad, &mut out) && out.len == 4);
    }

    #[test]
    fn ray_through_the_center_is_forward() {
        let d = projector().ray([400.0, 300.0]);
        assert!(d.distance(vec3(0.0, 0.0, -1.0)) < 1e-5);
    }

    #[test]
    fn box_outline_from_above_front_right_is_a_hexagon() {
        let pr =
            Projector::new(&Camera { pos: vec3(3.0, 3.0, 6.0), yaw: 0.3, pitch: -0.4 }, [0.0, 0.0], [800.0, 600.0]);
        let mut out = Poly::default();
        let b = Aabb { min: Vec3::ZERO, max: vec3(1.0, 1.0, 1.0) };
        assert!(pr.outline(&b, &mut out) && out.len == 6);
    }

    #[test]
    fn hull_of_a_square_with_inner_points_is_the_square() {
        let mut pts = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.5, 0.5], [0.2, 0.3], [0.7, 0.6], [0.4, 0.4]];
        assert_eq!(convex_hull(&mut pts), 4);
    }

    #[test]
    fn box_seen_from_above_front_right_shows_three_sides() {
        let b = Aabb { min: Vec3::ZERO, max: vec3(1.0, 1.0, 1.0) };
        let mut sides = Vec::new();
        faces(&b, vec3(5.0, 5.0, 5.0), |_, s| sides.push(s));
        assert_eq!(sides, [Side::Top, Side::Front, Side::Right]);
    }
}
