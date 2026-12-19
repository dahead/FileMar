//! The bell over each file (`model::bell`), while the bells are shown: a small brass bell hanging from an arm on a
//! thin post that rises from the back of the pedestal, its bottom as high as only a jump straight up from the file
//! reaches. Rung, it swings for a moment (left out with reduced motion); the file's flag shows whether it is
//! selected. Also what the bells' state means for the texts: the toast of the toggle and the file's key hint.

use super::render::{Canvas, ObjDraw, put};
use crate::model::{BELL_RISE as RISE, BELL_SIZE as SIZE};
use crate::model::{Bells, TILE_PX};
use crate::theme as tp;
use filemar_i18n::{t, tf};
use filemar_ui_base::geom::V2;
use filemar_view::art::{mix, scale};

const T: f32 = TILE_PX as f32;
/// How far left of the file's middle the post stands, and how far over the bell its arm runs (pixels).
const POST_DX: i32 = 21;
const ARM_ABOVE: i32 = 3;
const POST: u32 = 0xFF5A5650;
const BRASS: u32 = 0xFFD8B040;

impl Bells {
    /// Paints the post, arm and bell of object `o` with the camera at `cam`, if the bells are shown.
    pub(super) fn paint(self, c: &mut Canvas, o: &ObjDraw, cam: V2) {
        match self {
            Bells::Hidden => {}
            Bells::Shown => paint(c, o, cam),
        }
    }

    /// The toast after the bells were shown or hidden.
    pub(super) fn toast(self) -> &'static str {
        match self {
            Bells::Hidden => t("plat.bells_hidden"),
            Bells::Shown => t("plat.bells_shown"),
        }
    }

    /// A file's key hint with the keys to open, tag and pick up: with the bells shown, a jump straight up tags too.
    pub(super) fn file_hint(self, open: &str, tag: &str, pick_up: &str) -> String {
        match self {
            Bells::Hidden => tf!("plat.file_hint", open, tag, pick_up),
            Bells::Shown => tf!("plat.file_hint_bells", open, tag, pick_up),
        }
    }
}

/// Paints the post, arm and bell of object `o` with the camera at `cam`.
fn paint(c: &mut Canvas, o: &ObjDraw, cam: V2) {
    let (cx, cy) = (cam.x, cam.y);
    let (x, floor) = ((o.x - cx).round() as i32, (o.y - cy).round() as i32);
    let h = (SIZE * T).round() as i32;
    let bottom = (o.y - RISE * T - cy).round() as i32;
    let top = bottom - h;
    let arm = top - ARM_ABOVE;
    let blend = |c: &mut Canvas, px: i32, py: i32, p: u32| {
        if px >= 0 && py >= 0 && (px as usize) < c.w && (py as usize) < c.h {
            let i = py as usize * c.w + px as usize;
            c.px[i] = mix(c.px[i], p, o.alpha.clamp(0.0, 1.0));
        }
    };
    for py in arm..floor {
        blend(c, x - POST_DX, py, POST);
    }
    for px in x - POST_DX..=x {
        blend(c, px, arm, POST);
    }
    for py in arm + 1..top {
        blend(c, x, py, POST);
    }
    // A swing: the bell's mouth leans to the side, less and less.
    let swing = match o.rung.filter(|t| (0.0..tp::RING).contains(t)) {
        Some(t) => (t * tp::RING_SPEED).sin() * tp::RING_LEAN * (1.0 - t / tp::RING),
        None => 0.0,
    };
    for r in 0..h {
        let k = r as f32 / (h - 1).max(1) as f32;
        let half = 2 + (k * 4.0).round() as i32 + i32::from(r == h - 1);
        let shift = (swing * k).round() as i32;
        for dx in -half..=half {
            let shade = 0.75 + 0.45 * (1.0 - (dx + half) as f32 / (2 * half) as f32);
            let p = if dx.abs() == half || r == 0 { scale(BRASS, 0.55) } else { scale(BRASS, shade) };
            blend(c, x + dx + shift, top + r, p);
        }
    }
    let clapper = (swing * 1.4).round() as i32;
    put(c, x + clapper, bottom, scale(BRASS, 0.45));
    put(c, x + clapper + 1, bottom, scale(BRASS, 0.45));
}
