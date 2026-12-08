//! The landscape view's first-person camera (a position and two angles), its moves, and flights: time-based,
//! interruptible ease-out moves to a target pose (a new flight starts where the camera is, so it never jumps), and
//! travels that follow a way on the ground (the FSN view's ride along a wire).

use super::math::{Vec3, along, vec3};
use std::f32::consts::{PI, TAU};

/// Vertical field of view (radians).
pub(crate) const FOV_Y: f32 = 1.0;
/// Closest distance drawn (world units); geometry nearer than this is clipped away.
pub(crate) const NEAR: f32 = 0.1;
/// The eye stays this high above the ground.
pub(crate) const MIN_EYE_HEIGHT: f32 = 0.6;
/// The steepest the camera looks up or down (radians).
pub(crate) const MAX_PITCH: f32 = 1.5;

/// Where the camera is and where it looks: yaw 0 looks along -Z, a positive yaw turns right, a positive pitch
/// looks up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Camera {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

impl Camera {
    pub(crate) fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        vec3(sy * cp, sp, -cy * cp)
    }

    /// Forward along the ground (walking ignores the pitch).
    pub(crate) fn flat_forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        vec3(sy, 0.0, -cy)
    }

    pub(crate) fn right(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        vec3(cy, 0.0, sy)
    }

    pub(crate) fn up(&self) -> Vec3 {
        self.right().cross(self.forward())
    }

    /// This pose turned by `d_yaw` and `d_pitch` (the pitch kept short of straight up and down).
    pub(crate) fn turned(self, d_yaw: f32, d_pitch: f32) -> Camera {
        let yaw = (self.yaw + d_yaw).rem_euclid(TAU);
        Camera { yaw, pitch: (self.pitch + d_pitch).clamp(-MAX_PITCH, MAX_PITCH), ..self }
    }

    /// This pose moved by `delta` (never below the lowest eye height).
    pub(crate) fn moved(self, delta: Vec3) -> Camera {
        let mut pos = self.pos + delta;
        pos.y = pos.y.max(MIN_EYE_HEIGHT);
        Camera { pos, ..self }
    }

    /// The pose a fraction `t` (0..=1) of the way from `self` to `to` (the shorter way round for the yaw).
    pub(crate) fn lerp(&self, to: &Camera, t: f32) -> Camera {
        Camera {
            pos: self.pos.lerp(to.pos, t),
            yaw: (self.yaw + shortest_angle(self.yaw, to.yaw) * t).rem_euclid(TAU),
            pitch: self.pitch + (to.pitch - self.pitch) * t,
        }
    }
}

fn shortest_angle(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

/// Where a moving camera is, and whether it has arrived.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Underway {
    pub camera: Camera,
    pub arrived: bool,
}

impl Underway {
    fn arrived(camera: Camera) -> Underway {
        Underway { camera, arrived: true }
    }
}

/// A move of the camera to `to`, started at time `start` (seconds) from `from`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Flight {
    from: Camera,
    to: Camera,
    start: f64,
    duration: f32,
}

impl Flight {
    /// A flight from `from` to `to` lasting `duration` seconds (0: arrives at once).
    pub(crate) fn new(from: Camera, to: Camera, start: f64, duration: f32) -> Flight {
        Flight { from, to, start, duration }
    }

    /// The same flight heading for `to` instead: from where it is at `now`, arriving when it would have.
    pub(crate) fn retarget(&self, to: Camera, now: f64) -> Flight {
        let from = self.at(now).camera;
        let left = (self.start + f64::from(self.duration) - now).max(0.0) as f32;
        Flight { from, to, start: now, duration: left }
    }

    /// Where the flight is at time `now`.
    pub(crate) fn at(&self, now: f64) -> Underway {
        if self.duration <= 0.0 {
            return Underway::arrived(self.to);
        }
        let t = ((now - self.start) as f32 / self.duration).clamp(0.0, 1.0);
        if t >= 1.0 {
            return Underway::arrived(self.to);
        }
        // Ease-out (cubic): fast start, gentle arrival.
        let eased = 1.0 - (1.0 - t).powi(3);
        Underway { camera: self.from.lerp(&self.to, eased), arrived: false }
    }
}

/// A ride of the camera along a way on the ground to `to`: it follows the way's bends at the height and distance
/// from the way it ends at, starting where the camera was (that gap closes on the way), speeding up and slowing
/// down like a ride.
#[derive(Clone, Debug)]
pub(crate) struct Travel {
    way: Vec<Vec3>,
    from: Camera,
    to: Camera,
    start: f64,
    duration: f32,
}

impl Travel {
    /// A ride from `from` along `way` (at least two points, the last where `to` looks at) lasting `duration`
    /// seconds (0: arrives at once).
    pub(crate) fn new(from: Camera, to: Camera, way: Vec<Vec3>, start: f64, duration: f32) -> Travel {
        Travel { way, from, to, start, duration }
    }

    /// Where the ride is at time `now`.
    pub(crate) fn at(&self, now: f64) -> Underway {
        let (Some(&first), Some(&last)) = (self.way.first(), self.way.last()) else {
            return Underway::arrived(self.to);
        };
        if self.duration <= 0.0 {
            return Underway::arrived(self.to);
        }
        let t = ((now - self.start) as f32 / self.duration).clamp(0.0, 1.0);
        if t >= 1.0 {
            return Underway::arrived(self.to);
        }
        let k = t * t * (3.0 - 2.0 * t);
        let offset = self.to.pos - last;
        let gap = self.from.pos - (first + offset);
        let mut camera = self.from.lerp(&self.to, k);
        camera.pos = along(&self.way, k) + offset + gap * (1.0 - k);
        camera.pos.y = camera.pos.y.max(MIN_EYE_HEIGHT);
        Underway { camera, arrived: false }
    }
}
