//! The clock on the wall ([`objects`]): a round case and a white face with hands for hours, minutes and seconds. With
//! "Reduce motion" it has no hand for the seconds.

use crate::board::{linear, paper_material, turned_mesh};
use crate::model::ClockTime;
use crate::print::{Ink, Print, Side};
use chrono::{Local, Timelike as _};
use filemar_ui_base::anim::Motion;
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{Body, Material, Mesh, Object, Opacity, Sheet, Vertex};
use gpui::{AnyElement, App, IntoElement as _, Rgba, Styled as _, canvas};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::LazyLock;
use std::time::Duration;

/// The radius of the face and of the case around it, and how far the face is from the wall, in meters.
const FACE: f32 = 0.128;
const CASE: f32 = 0.145;
const FACE_FRONT: f32 = 0.018;
pub(super) const PIXELS: V2 = v2(640.0, 640.0);
/// Sides of what is round.
const SIDES: usize = 64;

const WHITE: Rgba = hex(0xFAF8F2);
const BLACK: Rgba = hex(0x1E1E20);
const RED: Rgba = hex(0xD0342A);
const CASE_COLOR: Rgba = hex(0x2B2D31);

/// Case and face of the clock that hangs at `placement`.
pub(super) fn objects(sheet: Sheet, placement: Affine3A) -> [Object; 2] {
    static RIM: LazyLock<Mesh> = LazyLock::new(|| {
        /// How far the rim stands out, and how round it is.
        const FRONT: f32 = 0.032;
        const ROUND: f32 = 0.005;
        let outline = [
            (CASE, 0.0),
            (CASE, FRONT - ROUND),
            (CASE - ROUND, FRONT),
            (FACE + ROUND, FRONT),
            (FACE, FRONT - ROUND),
            (FACE, FACE_FRONT),
        ];
        turned_mesh(&outline, SIDES)
    });
    static DISC: LazyLock<Mesh> = LazyLock::new(disc);
    let out_of_wall = Affine3A::from_rotation_x(FRAC_PI_2);
    let rim = Object {
        mesh: RIM.clone(),
        material: Material { roughness: 0.35, ..Material::matte(linear(CASE_COLOR)) },
        placement: placement * out_of_wall,
    };
    let face = Object {
        mesh: DISC.clone(),
        // Covers all behind it, but is drawn with what can be seen through: when only the hands move, the room is not
        // drawn anew.
        material: Material { body: Body::Glass(Opacity::FULL), ..paper_material(sheet) },
        placement: placement * Affine3A::from_translation(Vec3::Z * FACE_FRONT),
    };
    [rim, face]
}

/// The round face, with its sheet's middle at its own.
fn disc() -> Mesh {
    let vertex = |x: f32, y: f32| Vertex {
        position: [x * FACE, y * FACE, 0.0],
        normal: Vec3::Z.to_array(),
        uv: [0.5 + x / 2.0, 0.5 - y / 2.0],
    };
    let around = (0..SIDES).map(|side| (side as f32 / SIDES as f32 * TAU).sin_cos());
    let vertices = std::iter::once(vertex(0.0, 0.0)).chain(around.map(|(sin, cos)| vertex(cos, sin))).collect();
    let sides = SIDES as u32;
    let indices = (0..sides).flat_map(|side| [0, 1 + side, 1 + (side + 1) % sides]).collect();
    Mesh::new(vertices, indices).expect("the face has all its corners")
}

/// How long the hands stay where they are.
pub(super) fn lasts(motion: Motion) -> Duration {
    const SECOND: u32 = 1000;
    if motion.transitions_off() {
        return ClockTime::minute_lasts();
    }
    // A leap second counts on beyond the full second.
    let millis = Local::now().timestamp_subsec_millis() % SECOND;
    Duration::from_millis((SECOND - millis).into())
}

/// Where the hands point: shares of a turn, clockwise from the top.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hands {
    hours: f32,
    minutes: f32,
    seconds: Option<f32>,
}

impl Hands {
    fn now(motion: Motion) -> Hands {
        const PER_MINUTE: f32 = 60.0;
        const PER_HOUR: f32 = 60.0;
        const HOURS: f32 = 12.0;
        let now = Local::now();
        let seconds = (!motion.transitions_off()).then(|| now.second() as f32 / PER_MINUTE);
        let minutes = (now.minute() as f32 + seconds.unwrap_or_default()) / PER_HOUR;
        Hands { hours: ((now.hour() % 12) as f32 + minutes) / HOURS, minutes, seconds }
    }
}

pub(super) fn element(motion: Motion) -> AnyElement {
    let print = print(Hands::now(motion));
    let paint = move |bounds, (), window: &mut _, cx: &mut App| print.paint(bounds, 2.0 * FACE, window, cx);
    canvas(|_, _, _| (), paint).size_full().into_any_element()
}

fn print(hands: Hands) -> Print {
    const MARKS: usize = 60;
    const HOURS: usize = 12;
    const NUMBERS_AT: f32 = 0.095;
    const NUMBER: Ink = Ink::strong(0.024, BLACK);
    /// How far below the middle of a number its baseline is.
    const BASELINE: f32 = 0.0085;
    let mut print = Print::default();
    let middle = v2(FACE, FACE);
    // Clockwise from the top.
    let at = |turn: f32, far: f32| {
        let (sin, cos) = (turn * TAU).sin_cos();
        middle + v2(sin, -cos) * far
    };
    print.fill(Rect::from_min_size(V2::ZERO, middle * 2.0), WHITE);
    for mark in 0..MARKS {
        let turn = mark as f32 / MARKS as f32;
        let (from, wide) = if mark % (MARKS / HOURS) == 0 { (0.111, 0.0034) } else { (0.116, 0.0012) };
        print.line(at(turn, from), at(turn, 0.122), wide, BLACK);
    }
    for hour in 1..=HOURS {
        let place = at(hour as f32 / HOURS as f32, NUMBERS_AT) + v2(0.0, BASELINE);
        print.words(hour.to_string(), place, Side::Middle, NUMBER, FACE);
    }
    let mut hand = |turn: f32, back: f32, long: f32, wide: f32, color: Rgba| {
        print.line(at(turn, -back), at(turn, long), wide, color);
    };
    hand(hands.hours, 0.014, 0.066, 0.0075, BLACK);
    hand(hands.minutes, 0.016, 0.102, 0.005, BLACK);
    if let Some(seconds) = hands.seconds {
        hand(seconds, 0.026, 0.11, 0.0018, RED);
    }
    let dot = |radius: f32| crate::print::arc(middle, radius, 0.0, TAU);
    print.shape(dot(0.0072), if hands.seconds.is_some() { RED } else { BLACK });
    print
}
