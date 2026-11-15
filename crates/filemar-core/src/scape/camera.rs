//! The landscape view's first-person camera (a position and two angles), its moves, and flights: time-based,
//! interruptible ease-out moves to a target pose (a new flight starts where the camera is, so it never jumps).

use super::math::{Vec3, vec3};
use std::f32::consts::{PI, TAU};

/// Vertical field of view (radians).
pub const FOV_Y: f32 = 1.0;
/// Closest distance drawn (world units); geometry nearer than this is clipped away.
pub const NEAR: f32 = 0.1;
/// The eye stays this high above the ground.
pub const MIN_EYE_HEIGHT: f32 = 0.6;
const MAX_PITCH: f32 = 1.5;

/// Where the camera is and where it looks: yaw 0 looks along -Z, a positive yaw turns right, a positive pitch
/// looks up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Camera {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

impl Camera {
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        vec3(sy * cp, sp, -cy * cp)
    }

    /// Forward along the ground (walking ignores the pitch).
    pub fn flat_forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        vec3(sy, 0.0, -cy)
    }

    pub fn right(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        vec3(cy, 0.0, sy)
    }

    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward())
    }

    pub fn turn(&mut self, d_yaw: f32, d_pitch: f32) {
        self.yaw = (self.yaw + d_yaw).rem_euclid(TAU);
        self.pitch = (self.pitch + d_pitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    pub fn translate(&mut self, delta: Vec3) {
        self.pos = self.pos + delta;
        self.pos.y = self.pos.y.max(MIN_EYE_HEIGHT);
    }

    /// The pose a fraction `t` (0..=1) of the way from `self` to `to` (the shorter way round for the yaw).
    pub fn lerp(&self, to: &Camera, t: f32) -> Camera {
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

/// A move of the camera to `to`, started at time `start` (seconds) from `from`.
#[derive(Clone, Copy, Debug)]
pub struct Flight {
    from: Camera,
    to: Camera,
    start: f64,
    duration: f32,
}

impl Flight {
    /// A flight from `from` to `to` lasting `duration` seconds (0: arrives at once).
    pub fn new(from: Camera, to: Camera, start: f64, duration: f32) -> Flight {
        Flight { from, to, start, duration }
    }

    pub fn target(&self) -> &Camera {
        &self.to
    }

    /// The pose at time `now` and whether the flight has arrived.
    pub fn at(&self, now: f64) -> (Camera, bool) {
        if self.duration <= 0.0 {
            return (self.to, true);
        }
        let t = ((now - self.start) as f32 / self.duration).clamp(0.0, 1.0);
        if t >= 1.0 {
            return (self.to, true);
        }
        // Ease-out (cubic): fast start, gentle arrival.
        let eased = 1.0 - (1.0 - t).powi(3);
        (self.from.lerp(&self.to, eased), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-5
    }

    #[test]
    fn default_camera_looks_along_negative_z() {
        assert!(close(Camera::default().forward(), vec3(0.0, 0.0, -1.0)));
    }

    #[test]
    fn up_is_perpendicular_to_forward_and_right() {
        let c = Camera { pos: Vec3::ZERO, yaw: 0.7, pitch: -0.4 };
        assert!(c.up().dot(c.forward()).abs() < 1e-5 && c.up().dot(c.right()).abs() < 1e-5);
    }

    #[test]
    fn translate_keeps_the_eye_above_the_ground() {
        let mut c = Camera::default();
        c.translate(vec3(0.0, -10.0, 0.0));
        assert_eq!(c.pos.y, MIN_EYE_HEIGHT);
    }

    #[test]
    fn lerp_turns_the_short_way_round() {
        let a = Camera { yaw: 0.1, ..Camera::default() };
        let b = Camera { yaw: TAU - 0.1, ..Camera::default() };
        assert!((a.lerp(&b, 0.5).yaw - 0.0).abs() < 1e-5 || (a.lerp(&b, 0.5).yaw - TAU).abs() < 1e-5);
    }

    #[test]
    fn flight_arrives_after_its_duration() {
        let to = Camera { pos: vec3(1.0, 2.0, 3.0), yaw: 1.0, pitch: 0.2 };
        let f = Flight::new(Camera::default(), to, 10.0, 0.25);
        assert_eq!(f.at(10.3), (to, true));
    }

    #[test]
    fn flight_is_past_halfway_at_half_time() {
        let to = Camera { pos: vec3(10.0, 0.0, 0.0), ..Camera::default() };
        let (c, done) = Flight::new(Camera::default(), to, 0.0, 1.0).at(0.5);
        assert!(!done && c.pos.x > 5.0);
    }

    #[test]
    fn zero_duration_jumps() {
        let to = Camera { pos: vec3(4.0, 4.0, 4.0), ..Camera::default() };
        assert_eq!(Flight::new(Camera::default(), to, 0.0, 0.0).at(0.0), (to, true));
    }
}
