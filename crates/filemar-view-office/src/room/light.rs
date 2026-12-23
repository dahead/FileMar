//! The room's light: the sun and the sky through the window, the lamp under the ceiling and the one on the desk, and
//! what walls, ceiling and floor give back of them.

use super::{Lamp, Lamps};
use crate::model::Daylight;
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{Lighting, LinearRgb, Panel, Sun, Surroundings};

/// The middle of the window's opening, and half its width and height.
const WINDOW: Vec3 = Vec3::new(super::LEFT_WALL, 1.575, 1.2);
const WINDOW_HALF: (f32, f32) = (0.65, 0.625);
/// The light under the lamp's shade: its place and half its side.
const LAMP: Vec3 = Vec3::new(-0.1, 2.24, 1.75);
const LAMP_HALF: f32 = 0.17;
/// The light under the hood of the lamp on the desk: its place as seen from the lamp's, half its side, and where it
/// shines.
const DESK_LAMP: Vec3 = Vec3::new(-0.105, 0.31, 0.035);
const DESK_LAMP_HALF: f32 = 0.05;
const DESK_LAMP_TOWARDS: Vec3 = Vec3::new(-0.45, -1.0, 0.14);
/// The heights (degrees) between which the sun is shown: lower it would not reach into the room, higher it would
/// light only the sill.
const SHOWN_HEIGHT: (f32, f32) = (7.0, 58.0);
/// How far the sun stands to the front of the room in the morning and in the evening, for one meter to the left.
const SUN_ASIDE: (f32, f32) = (0.75, 0.25);

/// All light in the room with the lamp on the desk at `desk_lamp`.
pub(super) fn lighting(daylight: Daylight, lamps: Lamps, desk_lamp: Affine3A) -> Lighting {
    let day = daylight.day();
    let sky = Vec3::new(0.5, 0.64, 1.0).lerp(Vec3::new(0.8, 0.91, 1.0), day);
    let window = Panel {
        center: WINDOW,
        half_width: Vec3::new(0.0, 0.0, -WINDOW_HALF.0),
        half_height: Vec3::new(0.0, WINDOW_HALF.1, 0.0),
        light: light(sky, mix((0.9, 8.5), day)),
    };
    // What comes back from everything else in the room, by day and from the lamp.
    let (walls, shine) = match lamps.ceiling {
        Lamp::On => (mix((0.46, 0.22), day), mix((26.0, 12.0), day)),
        Lamp::Off => (0.0, 0.0),
    };
    let around = |by_day: Vec3, by_lamp: Vec3, by_night: Vec3| {
        let sum = by_day * day + by_lamp * walls + by_night * (1.0 - day);
        light(sum, 1.0)
    };
    let surroundings = Surroundings {
        above: around(Vec3::new(0.5, 0.485, 0.46), Vec3::new(0.9, 0.66, 0.42), Vec3::new(0.05, 0.06, 0.088)),
        around: around(Vec3::new(0.42, 0.39, 0.353), Vec3::new(1.0, 0.74, 0.47), Vec3::new(0.054, 0.064, 0.092)),
        below: around(Vec3::new(0.3, 0.246, 0.192), Vec3::new(1.0, 0.66, 0.38), Vec3::new(0.042, 0.046, 0.06)),
    };
    let warm = Vec3::new(1.0, 0.72, 0.43);
    let ceiling = match lamps.ceiling {
        // One down onto the desk, one through the shade towards the pinboard.
        Lamp::On => {
            vec![
                shining(LAMP, LAMP_HALF, Vec3::NEG_Y, light(warm, shine)),
                shining(LAMP, LAMP_HALF, Vec3::new(0.0, -0.62, -1.0), light(warm, shine)),
            ]
        }
        Lamp::Off => Vec::new(),
    };
    let desk = match lamps.desk {
        Lamp::On => {
            let (at, towards) = (desk_lamp.transform_point3(DESK_LAMP), desk_lamp.transform_vector3(DESK_LAMP_TOWARDS));
            Some(shining(at, DESK_LAMP_HALF, towards, light(warm, mix((34.0, 24.0), day))))
        }
        Lamp::Off => None,
    };
    let panels = std::iter::once(window).chain(ceiling).chain(desk).collect();
    Lighting::new(sun(daylight), surroundings, panels).expect("the window and the lamps are as many lights as allowed")
}

fn sun(daylight: Daylight) -> Option<Sun> {
    const LIGHT: f32 = 3.0;
    if daylight.sun() == 0.0 {
        return None;
    }
    let towards = sun_towards(daylight, daylight.height().clamp(SHOWN_HEIGHT.0, SHOWN_HEIGHT.1));
    let warmth = ((daylight.height() - 2.0) / 14.0).clamp(0.0, 1.0);
    let color = Vec3::new(1.0, 0.5, 0.22).lerp(Vec3::new(1.0, 0.93, 0.82), warmth);
    // A little larger than the real one, so that shadows get as soft as one expects them in a room.
    Sun::new(towards, light(color, LIGHT * daylight.sun()), 2.0 * Sun::REAL_RADIUS)
}

/// Where the sun is seen from the room when it stands `height` degrees over the horizon.
pub(super) fn sun_towards(daylight: Daylight, height: f32) -> Vec3 {
    Vec3::new(-1.0, height.to_radians().tan(), mix(SUN_ASIDE, daylight.way()))
}

/// The light of a lamp at `lamp`, `half` its side in size, towards `towards`.
fn shining(lamp: Vec3, half: f32, towards: Vec3, light: LinearRgb) -> Panel {
    let right = Vec3::NEG_X;
    let up = towards.normalize().cross(right);
    Panel { center: lamp, half_width: right * half, half_height: up * half, light }
}

fn light(color: Vec3, strength: f32) -> LinearRgb {
    LinearRgb::new(color.x, color.y, color.z).times(strength)
}

fn mix((from, to): (f32, f32), part: f32) -> f32 {
    from + (to - from) * part
}
