//! World → screen for the landscape view without matrices: a point goes into view space by three dot products
//! with the camera basis and onto the screen by one division. Faces are clipped against the near plane
//! (Sutherland–Hodgman) into a fixed array, so projecting allocates nothing. Segments are also clipped to the
//! viewport: a line reaching behind the eye would otherwise end hundreds of thousands of pixels away, and the GPU
//! rasterizes such long thin triangles with gaps.

use super::camera::{Camera, FOV_Y, NEAR};
use super::math::{Aabb, Vec3};

/// A screen point (pixels).
pub(crate) type P2 = [f32; 2];

/// A convex screen polygon: a quad clipped against one plane (at most five corners) or a box's outline (at most
/// six).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Poly {
    pub pts: [P2; 8],
    pub len: usize,
}

impl Poly {
    pub(crate) fn points(&self) -> &[P2] {
        &self.pts[..self.len]
    }
}

/// The visible side of a box (its outward direction); the painter shades each side differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Top,
    /// +Z (towards the default camera).
    Front,
    Back,
    /// +X.
    Right,
    Left,
}

pub(crate) struct Projector {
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
    /// The viewport with a margin (segments are clipped to it).
    lo: P2,
    hi: P2,
}

/// Pixels a clipped segment may reach beyond the viewport (so its line width never ends inside).
const SEGMENT_MARGIN: f32 = 8.0;

impl Projector {
    /// The projection of `camera` onto a viewport at `origin` (pixels) of `size`.
    pub(crate) fn new(camera: &Camera, origin: P2, size: P2) -> Projector {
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
            lo: [origin[0] - SEGMENT_MARGIN, origin[1] - SEGMENT_MARGIN],
            hi: [origin[0] + size[0] + SEGMENT_MARGIN, origin[1] + size[1] + SEGMENT_MARGIN],
        }
    }

    pub(crate) fn eye(&self) -> Vec3 {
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
    pub(crate) fn point(&self, p: Vec3) -> Option<P2> {
        let v = self.view(p);
        (v.z > NEAR).then(|| self.screen(v))
    }

    /// The quad `world` clipped to the near plane and projected; `false` when nothing is in front.
    pub(crate) fn polygon(&self, world: &[Vec3; 4], out: &mut Poly) -> bool {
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

    /// The segment `a`–`b` clipped to the near plane, projected and clipped to the viewport.
    pub(crate) fn segment(&self, a: Vec3, b: Vec3) -> Option<(P2, P2)> {
        let (mut va, mut vb) = (self.view(a), self.view(b));
        match (va.z > NEAR, vb.z > NEAR) {
            (false, false) => return None,
            (true, false) => vb = va + (vb - va) * ((NEAR - va.z) / (vb.z - va.z)),
            (false, true) => va = vb + (va - vb) * ((NEAR - vb.z) / (va.z - vb.z)),
            (true, true) => {}
        }
        clip_2d(self.screen(va), self.screen(vb), self.lo, self.hi)
    }

    /// Whether the sphere around `b` may be in the view (a cheap test, it may say yes for a box just outside).
    pub(crate) fn may_see(&self, b: &Aabb) -> bool {
        let (c, r) = (self.view(b.center()), b.radius());
        c.z + r > NEAR && c.x.abs() <= c.z * self.tan_x + r * 1.5 && c.y.abs() <= c.z * self.tan_y + r * 1.5
    }

    /// Screen size (pixels) of a length `size` seen at distance `dist`.
    pub(crate) fn pixels(&self, size: f32, dist: f32) -> f32 {
        size * self.focal / dist.max(NEAR)
    }

    /// The outline of box `b` on the screen (the convex hull of its corners); `false` when a corner lies behind
    /// the near plane (paint its sides then).
    pub(crate) fn outline(&self, b: &Aabb, out: &mut Poly) -> bool {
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
    pub(crate) fn ray(&self, p: P2) -> Vec3 {
        let x = (p[0] - self.cx) / self.focal;
        let y = (self.cy - p[1]) / self.focal;
        (self.fwd + self.right * x + self.up * y).normalize()
    }
}

/// The part of the segment `a`–`b` inside the rectangle `lo`..`hi` (Liang–Barsky).
fn clip_2d(a: P2, b: P2, lo: P2, hi: P2) -> Option<(P2, P2)> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for axis in 0..2 {
        for (p, q) in [(-d[axis], a[axis] - lo[axis]), (d[axis], hi[axis] - a[axis])] {
            if p == 0.0 {
                if q < 0.0 {
                    return None;
                }
            } else if p < 0.0 {
                t0 = t0.max(q / p);
            } else {
                t1 = t1.min(q / p);
            }
        }
    }
    let at = |t: f32| [a[0] + d[0] * t, a[1] + d[1] * t];
    (t0 < t1).then(|| (at(t0), at(t1)))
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
pub(crate) fn faces(b: &Aabb, eye: Vec3, mut face: impl FnMut([Vec3; 4], Side)) {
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
