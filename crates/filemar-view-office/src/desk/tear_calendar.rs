//! The calendar to tear off: its uppermost leaf shows today.

use crate::board::held_paper;
use crate::board::paper::{INK, RED, SOFT_INK};
use crate::dates::{day_of_month, month_name, today, weekday_name};
use crate::print::{Ink, Print, Side};
use filemar_fs::day::Day;
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{Object, Sheet};
use gpui::{AnyElement, App, IntoElement as _, Styled as _, canvas};

/// The leaf's size in meters and the pixels it is laid out in.
const LEAF: V2 = v2(0.104, 0.122);
pub(super) const PIXELS: V2 = v2(416.0, 488.0);

/// How the calendar stands in the room.
pub(crate) fn placement() -> Affine3A {
    const PLACE: Vec3 = Vec3::new(1.0, 0.74, 0.27);
    const TURN: f32 = -0.28;
    Affine3A::from_translation(PLACE) * Affine3A::from_rotation_y(TURN)
}

pub(super) fn leaf(sheet: Sheet) -> Object {
    /// The foot of the leaning block, how far (radians) it leans back, and the leaf's middle on it.
    const FOOT: Vec3 = Vec3::new(0.0, 0.004, 0.0);
    const LEAN: f32 = -0.2;
    const MIDDLE: Vec3 = Vec3::new(0.0, 0.082, 0.0112);
    let on_block =
        Affine3A::from_translation(FOOT) * Affine3A::from_rotation_x(LEAN) * Affine3A::from_translation(MIDDLE);
    held_paper(sheet, LEAF, placement() * on_block)
}

pub(super) fn element() -> AnyElement {
    let print = print(today());
    let paint = move |bounds, (), window: &mut _, cx: &mut App| print.paint(bounds, LEAF.x, window, cx);
    canvas(|_, _, _| (), paint).size_full().into_any_element()
}

fn print(day: Day) -> Print {
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, LEAF), hex(0xFBF6EA));
    let middle = LEAF.x / 2.0;
    let mut line = |text: String, y: f32, ink: Ink| print.words(text, v2(middle, y), Side::Middle, ink, LEAF.x * 0.9);
    line(month_name(day).to_owned(), 0.032, Ink::printed(0.0145, SOFT_INK));
    line(day_of_month(day).to_string(), 0.086, Ink::strong(0.058, RED));
    line(weekday_name(day.weekday()).to_owned(), 0.109, Ink::printed(0.0145, INK));
    print
}
