//! The landscape's sky by the clock: how much night and how much twilight (dawn, dusk) the local time of day
//! brings, and the stars, fixed directions in the sky (the same every frame, so they never flicker).

use super::math::{Vec3, vec3};
use chrono::Timelike;
use filemar_fs::time::Timestamp;

/// The light of an hour: `night` 0 (day) to 1 (deep night), `twilight` 0 to 1 at the middle of dawn and dusk.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Daylight {
    pub night: f32,
    pub twilight: f32,
}

/// Middle of dawn and of dusk (hours), and how long either takes on each side of it.
const DAWN: f32 = 6.0;
const DUSK: f32 = 20.0;
const TWILIGHT_HALF: f32 = 1.5;

/// The light at local `hour` (0…24).
pub(crate) fn daylight(hour: f32) -> Daylight {
    let ramp = |from: f32, to: f32| ((hour - from) / (to - from)).clamp(0.0, 1.0);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    // Night fades out over dawn and in over dusk.
    let night = 1.0 - smooth(ramp(DAWN - TWILIGHT_HALF, DAWN + TWILIGHT_HALF))
        + smooth(ramp(DUSK - TWILIGHT_HALF, DUSK + TWILIGHT_HALF));
    let bump = |mid: f32| (1.0 - (hour - mid).abs() / TWILIGHT_HALF).max(0.0);
    Daylight { night: night.clamp(0.0, 1.0), twilight: smooth(bump(DAWN).max(bump(DUSK))) }
}

/// The local hour (0…24) of `now`; noon when the time zone cannot place it.
pub(crate) fn local_hour(now: Timestamp) -> f32 {
    now.local().map_or(12.0, |t| t.hour() as f32 + t.minute() as f32 / 60.0)
}

/// A star: its direction from the eye (normalized, above the horizon), size and brightness (both 0…1).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Star {
    pub dir: Vec3,
    pub size: f32,
    pub bright: f32,
}

/// The `i`-th star.
pub(crate) fn star(i: u32) -> Star {
    let yaw = hash(i, 1) * std::f32::consts::TAU;
    // More stars near the horizon than overhead, as a sphere has.
    let elevation = (0.03 + hash(i, 2) * 0.97).asin() * 0.95;
    let (se, ce) = elevation.sin_cos();
    let (sy, cy) = yaw.sin_cos();
    Star { dir: vec3(sy * ce, se, -cy * ce), size: hash(i, 3), bright: hash(i, 4) }
}

/// A number in 0…1 from `i` and `k`.
fn hash(i: u32, k: u32) -> f32 {
    let x = i.wrapping_mul(0x9E37_79B1) ^ k.wrapping_mul(0x85EB_CA77);
    let x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    ((x ^ (x >> 13)) >> 8) as f32 / (1u32 << 24) as f32
}
