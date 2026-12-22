//! The tape measure on the desk ([`Tape`]), the switch for placing things: its tape is pulled out as long as the user does
//! that, and snaps back afterwards (at once with "Reduce motion"). The case is a model, tape and label are printed here.

use super::Handling;
use crate::board::block;
use crate::print::{Ink, Print, Side};
use filemar_ui_base::anim::Motion;
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{LinearRgb, Material, Mesh, Object, Picture, Sheet, Sides, Vertex};
use gpui::{AnyElement, App, IntoElement as _, Rgba, Styled as _, canvas};
use std::f32::consts::TAU;
use std::sync::LazyLock;
use std::time::Duration;

/// The size in meters of the tape that is seen when it is pulled out, and the pixels it is laid out in.
const TAPE: V2 = v2(0.24, 0.019);
pub(super) const TAPE_PIXELS: V2 = v2(1440.0, 114.0);
/// The side of the square around the round label, and its pixels.
const LABEL: f32 = 0.051;
pub(super) const LABEL_PIXELS: V2 = v2(408.0, 408.0);

/// How much of the tape is always out: the hook does not fit into the case.
const LEAST: f32 = 0.004;
/// How long pulling it out and snapping back take, in seconds.
const PULLS: f64 = 0.42;
const SNAPS: f64 = 0.16;
/// A frame of the movement.
const FRAME: Duration = Duration::from_millis(16);

const YELLOW: Rgba = hex(0xF7C416);
const BLACK: Rgba = hex(0x15130F);
const RED: Rgba = hex(0xC4201A);
const WHITE: Rgba = hex(0xFAFAF7);

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Tape {
    /// When (seconds of the animation clock) it was last pulled out or let go; `None`: not yet.
    since: Option<f64>,
}

impl Tape {
    /// The user pulls it out or lets it go at `now`.
    pub(super) fn moves(&mut self, now: f64) {
        self.since = Some(now);
    }

    /// How much of it is out, in meters.
    fn length(self, handling: Handling, now: f64, motion: Motion) -> f32 {
        let takes = match handling {
            Handling::Placing => PULLS,
            Handling::Using => SNAPS,
        };
        let done = match self.since {
            Some(since) if !motion.transitions_off() => ((now - since) / takes).clamp(0.0, 1.0) as f32,
            Some(_) | None => 1.0,
        };
        let out = match handling {
            // It gets slower towards the end.
            Handling::Placing => 1.0 - (1.0 - done).powi(3),
            // It gets faster.
            Handling::Using => 1.0 - done * done,
        };
        LEAST + (TAPE.x - LEAST) * out
    }

    /// How long it stays as it is; `None` until it is used.
    pub(super) fn lasts(self, now: f64, motion: Motion) -> Option<Duration> {
        let moves = self.since.is_some_and(|since| now - since < PULLS) && !motion.transitions_off();
        moves.then_some(FRAME)
    }
}

/// How the tape measure looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TapeLook {
    stands: Affine3A,
    length: f32,
}

impl TapeLook {
    pub(super) fn now(stands: Affine3A, tape: Tape, handling: Handling, now: f64, motion: Motion) -> TapeLook {
        TapeLook { stands, length: tape.length(handling, now, motion) }
    }

    /// The tape with its hook, and the label.
    pub(super) fn objects(self, tape: Sheet, label: Sheet) -> [Object; 4] {
        /// The mouth of the case, where the tape comes out to the left, and the front with the label.
        const MOUTH: Vec3 = Vec3::new(-0.0355, 0.0042, 0.0);
        const FRONT: Vec3 = Vec3::new(0.0, 0.032, 0.0174);
        /// The hook: a plate before the tape's end and one on it.
        const PLATE: Vec3 = Vec3::new(0.0012, 0.0105, 0.017);
        const TONGUE: Vec3 = Vec3::new(0.01, 0.0009, 0.012);
        const STEEL: Rgba = hex(0xAEB2B8);
        const ROUGHNESS: f32 = 0.35;
        let end = MOUTH - Vec3::X * self.length;
        let hook = |middle: Vec3, size: Vec3| {
            let mut part = block(middle, size, STEEL, ROUGHNESS);
            part.material.metalness = 1.0;
            part.moved(self.stands)
        };
        let printed = |mesh: Mesh, sheet: Sheet, at: Vec3| Object {
            mesh,
            material: varnished(sheet),
            placement: self.stands * Affine3A::from_translation(at),
        };
        [
            printed(tape_mesh(self.length), tape, MOUTH),
            hook(end + Vec3::Y * (PLATE.y / 2.0 - MOUTH.y + 0.0003), PLATE),
            hook(end + Vec3::new(TONGUE.x / 2.0, 0.0008, 0.0), TONGUE),
            printed(LABEL_SHAPE.clone(), label, FRONT),
        ]
    }
}

/// Something printed with `sheet` under a clear varnish.
fn varnished(sheet: Sheet) -> Material {
    const WHITENESS: f32 = 0.7;
    /// So little light of its own that it can still be read in the dark.
    const GLOW: f32 = 0.12;
    Material {
        picture: Some(Picture::Sheet(sheet)),
        glow: LinearRgb::WHITE.times(GLOW),
        roughness: 0.4,
        sides: Sides::Both,
        ..Material::matte(LinearRgb::WHITE.times(WHITENESS))
    }
}

/// The last `length` meters of the tape, to the left of the origin. It is bent up at its edges, as steel tapes are.
fn tape_mesh(length: f32) -> Mesh {
    const ROWS: usize = 6;
    /// How far (meters) the edges are above the middle.
    const BEND: f32 = 0.0018;
    let mut vertices = Vec::new();
    for row in 0..=ROWS {
        let v = row as f32 / ROWS as f32;
        let aside = v * 2.0 - 1.0;
        let slope = BEND * 2.0 * aside / (TAPE.y / 2.0);
        let normal = Vec3::new(0.0, 1.0, -slope).normalize().to_array();
        for (x, u) in [(-length, 0.0), (0.0, length / TAPE.x)] {
            let position = [x, BEND * aside * aside, aside * TAPE.y / 2.0];
            vertices.push(Vertex { position, normal, uv: [u, v] });
        }
    }
    let indices = (0..ROWS as u32).flat_map(|row| [0, 2, 3, 0, 3, 1].map(|corner| row * 2 + corner)).collect();
    Mesh::new(vertices, indices).expect("the tape has all its corners")
}

/// The round label, facing the user.
static LABEL_SHAPE: LazyLock<Mesh> = LazyLock::new(|| {
    const SIDES: u32 = 64;
    let vertex = |x: f32, y: f32| Vertex {
        position: [x * LABEL / 2.0, y * LABEL / 2.0, 0.0],
        normal: Vec3::Z.to_array(),
        uv: [0.5 + x / 2.0, 0.5 - y / 2.0],
    };
    let rim = (0..SIDES).map(|side| (side as f32 / SIDES as f32 * TAU).sin_cos()).map(|(sin, cos)| vertex(cos, sin));
    let vertices = std::iter::once(vertex(0.0, 0.0)).chain(rim).collect();
    let indices = (0..SIDES).flat_map(|side| [0, side + 1, (side + 1) % SIDES + 1]).collect();
    Mesh::new(vertices, indices).expect("the label has all its corners")
});

fn element(print: Print, width: f32) -> AnyElement {
    let paint = move |bounds, (), window: &mut _, cx: &mut App| print.paint(bounds, width, window, cx);
    canvas(|_, _, _| (), paint).size_full().into_any_element()
}

/// The scale: a line for each millimeter, longer ones for 5 and 10, and the centimeters from the hook on.
pub(super) fn tape_element() -> AnyElement {
    const MILLIMETER: f32 = 0.001;
    const LINE: f32 = 0.00022;
    const SMALL: f32 = 0.0035;
    const MIDDLE: f32 = 0.005;
    const LONG: f32 = 0.0072;
    const LETTERS: f32 = 0.0082;
    const BASELINE: f32 = 0.0158;
    /// Every so many centimeters the number is red.
    const RED_EVERY: usize = 10;
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, TAPE), YELLOW);
    for step in 1..(TAPE.x / MILLIMETER).round() as usize {
        let x = step as f32 * MILLIMETER;
        let long = match step {
            _ if step.is_multiple_of(10) => LONG,
            _ if step.is_multiple_of(5) => MIDDLE,
            _ => SMALL,
        };
        print.fill(Rect::from_min_size(v2(x - LINE / 2.0, 0.0), v2(LINE, long)), BLACK);
        if step.is_multiple_of(10) {
            let centimeters = step / 10;
            let color = if centimeters.is_multiple_of(RED_EVERY) { RED } else { BLACK };
            print.words(centimeters.to_string(), v2(x, BASELINE), Side::Middle, Ink::strong(LETTERS, color), 0.01);
        }
    }
    element(print, TAPE.x)
}

/// The label: the maker above, the length below.
pub(super) fn label_element() -> AnyElement {
    let mut print = Print::default();
    let half = v2(LABEL, LABEL / 2.0);
    print.fill(Rect::from_min_size(V2::ZERO, half), YELLOW);
    print.fill(Rect::from_min_size(v2(0.0, LABEL / 2.0), half), BLACK);
    let mut line = |text: &str, y: f32, ink: Ink| {
        print.words(text, v2(LABEL / 2.0, y), Side::Middle, ink, LABEL);
    };
    line("filemar", 0.0212, Ink::strong(0.0102, BLACK));
    line("5 m", 0.0408, Ink::strong(0.0145, WHITE));
    element(print, LABEL)
}
