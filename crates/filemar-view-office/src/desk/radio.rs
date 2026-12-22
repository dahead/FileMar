//! The clock radio's display: the time in seven-segment digits, and beside it the time the timer has left and what it
//! runs for, or what the radio calls the user for. A call blinks for a while and then stays until it is answered.

use crate::clockwork::{self, Announcement};
use crate::dates::today;
use crate::keeper::keeper;
use crate::model::{ClockTime, Stretch};
use crate::print::{Ink, Print, Side};
use crate::room::pane;
use crate::wording::{length_text, stretch_name};
use filemar_i18n::tf;
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{Object, Sheet};
use gpui::{AnyElement, App, IntoElement as _, Rgba, Styled as _, canvas};
use std::time::{Duration, Instant};

/// The display's size in meters and the pixels it is laid out in.
const SIZE: V2 = v2(0.2, 0.0694);
pub(super) const PIXELS: V2 = v2(720.0, 250.0);
/// The radio's place on the desk and how far (radians) it is turned, as its model has it.
const RADIO: Vec3 = Vec3::new(0.7, 0.74, 0.28);
const TURN: f32 = -0.16;
/// The display's middle on the radio, just before the glass.
const MIDDLE: Vec3 = Vec3::new(-0.032, 0.063, 0.0536);

/// How long the display is lit and dark by turns, and how long it does that for a call.
pub(super) const BLINK: Duration = Duration::from_millis(500);
const BLINKS_FOR: Duration = Duration::from_secs(60);

const RED: Rgba = hex(0xFF4A36);
const RED_OFF: Rgba = hex(0x2A0A07);
const AMBER: Rgba = hex(0xFFB03A);
const AMBER_OFF: Rgba = hex(0x241503);
const GROUND: Rgba = hex(0x0D0403);
const LIT_GROUND: Rgba = hex(0x4A0D08);

pub(super) fn display(sheet: Sheet) -> Object {
    let placement =
        Affine3A::from_translation(RADIO) * Affine3A::from_rotation_y(TURN) * Affine3A::from_translation(MIDDLE);
    pane(sheet, SIZE, placement)
}

pub(super) fn blinks(call: &Announcement) -> bool {
    call.age < BLINKS_FOR
}

/// How long until the clock shows another minute.
pub(super) fn minute_lasts() -> Duration {
    ClockTime::minute_lasts()
}

pub(super) fn element(cx: &App) -> AnyElement {
    let print = print(cx);
    let paint = move |bounds, (), window: &mut _, cx: &mut App| print.paint(bounds, SIZE.x, window, cx);
    canvas(|_, _, _| (), paint).size_full().into_any_element()
}

/// Meters for pixels of the display.
fn meters(at: V2) -> V2 {
    at * (SIZE.x / PIXELS.x)
}

fn print(cx: &App) -> Print {
    const LEFT: f32 = 34.0;
    const LINE: f32 = 652.0;
    let mut print = Print::default();
    let call = clockwork::announcement(cx);
    let lit =
        call.as_ref().is_some_and(|call| blinks(call) && (call.age.as_millis() / BLINK.as_millis()).is_multiple_of(2));
    print.fill(Rect::from_min_size(V2::ZERO, SIZE), if lit { LIT_GROUND } else { GROUND });
    let time = ClockTime::now().to_string();
    let timer = clockwork::timer(cx);
    let runs = timer.is_running() || timer.is_held();
    if call.is_none() && !runs {
        digits(&mut print, &time, v2(LEFT + 90.0, 45.0), 160.0, RED, RED_OFF);
        return print;
    }
    digits(&mut print, &time, v2(LEFT, 26.0), 118.0, RED, RED_OFF);
    if runs {
        const MINUTE: u64 = 60;
        // Rounded up, so that a timer just started shows its whole time.
        let left = timer.left(Instant::now()).as_millis().div_ceil(1000) as u64;
        let left = format!("{:02}:{:02}", left / MINUTE, left % MINUTE);
        digits(&mut print, &left, v2(440.0, 56.0), 62.0, AMBER, AMBER_OFF);
    }
    let line = call.map_or_else(|| purpose_text(cx), |call| call.text);
    let ink = Ink::printed(meters(v2(36.0, 0.0)).x, AMBER);
    print.words(line, meters(v2(LEFT, 214.0)), Side::Start, ink, meters(v2(LINE, 0.0)).x);
    print
}

/// What the timer runs for; for a project with the time worked on it today.
fn purpose_text(cx: &App) -> String {
    let timer = clockwork::timer(cx);
    let project = timer.purpose().project().filter(|_| timer.stretch() == Stretch::Work);
    let text = match project.and_then(|id| keeper(cx).office(cx).project(id)) {
        Some(project) => {
            let unwritten = timer.unwritten(Instant::now()).map_or(Duration::ZERO, |(_, time)| time);
            format!("{} · {}", project.name, length_text(project.times.total_on(today()) + unwritten))
        }
        None => stretch_name(timer.stretch()).to_owned(),
    };
    if timer.is_held() { tf!("office.interrupted", text) } else { text }
}

/// Draws `text` of digits and colons, `height` pixels high from `at` on.
fn digits(print: &mut Print, text: &str, at: V2, height: f32, on: Rgba, off: Rgba) {
    /// The segments lit for each digit: top, upper right, lower right, bottom, lower left, upper left, middle.
    const LIT: [[bool; 7]; 10] = {
        const fn segments(bits: u8) -> [bool; 7] {
            let mut lit = [false; 7];
            let mut index = 0;
            while index < lit.len() {
                lit[index] = bits >> (6 - index) & 1 == 1;
                index += 1;
            }
            lit
        }
        [
            segments(0b1111110),
            segments(0b0110000),
            segments(0b1101101),
            segments(0b1111001),
            segments(0b0110011),
            segments(0b1011011),
            segments(0b1011111),
            segments(0b1110000),
            segments(0b1111111),
            segments(0b1111011),
        ]
    };
    let (width, thick) = (height * 0.52, height * 0.13);
    let (across, upright) = (v2(width - 1.2 * thick, thick), v2(thick, height / 2.0 - thick));
    let (upper, lower) = (0.6 * thick, height / 2.0 + 0.4 * thick);
    let segments = [
        (v2(0.6 * thick, 0.0), across),
        (v2(width - thick, upper), upright),
        (v2(width - thick, lower), upright),
        (v2(0.6 * thick, height - thick), across),
        (v2(0.0, lower), upright),
        (v2(0.0, upper), upright),
        (v2(0.6 * thick, (height - thick) / 2.0), across),
    ];
    let mut bar = |corner: V2, size: V2, color| {
        print.fill(Rect::from_min_size(meters(corner), meters(size)), color);
    };
    let mut x = at.x;
    for character in text.chars() {
        match character.to_digit(10) {
            Some(digit) => {
                for ((corner, size), lit) in segments.into_iter().zip(LIT[digit as usize]) {
                    bar(v2(x, at.y) + corner, size, if lit { on } else { off });
                }
                x += width + 1.5 * thick;
            }
            None => {
                for y in [0.28, 0.64] {
                    bar(v2(x + 0.3 * thick, at.y + y * height), v2(thick, thick), on);
                }
                x += 2.6 * thick;
            }
        }
    }
}
