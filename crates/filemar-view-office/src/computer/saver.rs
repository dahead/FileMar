//! The screen saver: the program's name drifts over the dark screen and bounces off its edges, each time in another
//! color. With "Reduce motion" it stands still and has another place each time the light outside changes.

use super::PALE;
use crate::model::ClockTime;
use filemar_i18n::tn;
use filemar_ui_base::anim::{self, Motion};
use filemar_ui_base::color::hex;
use gpui::{AnyElement, Div, FontWeight, IntoElement as _, ParentElement as _, Rgba, Styled as _, div, px};
use std::time::Duration;

/// A frame of the movement.
const FRAME: Duration = Duration::from_millis(33);

/// The seconds from one side to the other and from the top to the bottom. They have no small common multiple, so that
/// the way does not soon repeat itself.
const ACROSS: f64 = 11.3;
const DOWN: f64 = 6.7;

/// The colors it goes through.
const COLORS: [Rgba; 6] = [hex(0x5D8FD0), hex(0xE0574F), hex(0x4FB477), hex(0xE3B341), hex(0xB070D8), hex(0x3FB6C6)];

/// Where the name is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drift {
    /// The parts (0 to 1) of the free room that are to its left and above it.
    left: f32,
    above: f32,
    /// How many edges it has met.
    bounces: usize,
}

impl Drift {
    /// After `seconds` on its way.
    fn after(seconds: f64) -> Drift {
        // There and back again.
        let along = |ways: f64| (1.0 - (ways.rem_euclid(2.0) - 1.0).abs()) as f32;
        let (across, down) = (seconds / ACROSS, seconds / DOWN);
        Drift { left: along(across), above: along(down), bounces: across as usize + down as usize }
    }

    fn now(motion: Motion) -> Drift {
        /// How far it is on its way from one still place to the next.
        const STRIDE: f64 = 4.1;
        if motion.transitions_off() {
            const MINUTES_PER_PLACE: u16 = 5;
            return Drift::after(f64::from(ClockTime::shown_now().minutes() / MINUTES_PER_PLACE) * STRIDE);
        }
        Drift::after(anim::now())
    }

    fn color(self) -> Rgba {
        COLORS[self.bounces % COLORS.len()]
    }
}

/// How long it stays as it is; `None` while it stands still.
pub(super) fn lasts(motion: Motion) -> Option<Duration> {
    (!motion.transitions_off()).then_some(FRAME)
}

/// The dark screen with the name, below which it says that `suggestions` wait.
pub(super) fn element(suggestions: usize, motion: Motion) -> AnyElement {
    let drift = Drift::now(motion);
    let waiting = (suggestions > 0).then(|| {
        let text = tn!("office.pc_suggestions_wait", suggestions);
        div().text_size(px(17.0)).font_weight(FontWeight::NORMAL).text_color(PALE).child(text)
    });
    let name = div()
        .flex_none()
        .text_size(px(44.0))
        .line_height(px(48.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(drift.color())
        .child("filemar")
        .children(waiting);
    // The free room is shared out on both sides, so that the name meets the edges whatever its size.
    let room = |part: f32| -> Div { div().flex_basis(px(0.0)).flex_grow(part) };
    let row = div().flex_none().flex().child(room(drift.left)).child(name).child(room(1.0 - drift.left));
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(hex(0x07090C))
        .child(room(drift.above))
        .child(row)
        .child(room(1.0 - drift.above))
        .into_any_element()
}
