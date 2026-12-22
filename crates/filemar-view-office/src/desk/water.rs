//! The glass of water on the desk. It gets emptier with every sip, and wobbles now and then once the user should drink
//! (not with "Reduce motion").

use crate::board::{linear, turned_mesh};
use crate::clockwork;
use filemar_ui_base::anim::Motion;
use filemar_ui_base::color::hex;
use gpui::space::glam::{Affine3A, Quat, Vec3};
use gpui::space::{Coat, Material, Object, Sides};
use gpui::{App, Rgba};
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

/// Where it stands.
const PLACE: Vec3 = Vec3::new(-0.32, 0.74, 0.36);

/// It wobbles this long, and again after this time.
const WOBBLE: Duration = Duration::from_millis(1400);
const EVERY: Duration = Duration::from_secs(15);
/// A frame of the movement.
const FRAME: Duration = Duration::from_millis(33);

/// How the glass looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GlassLook {
    /// 0 (empty) to 1.
    level: f32,
    /// How far (radians) it leans to the right.
    lean: f32,
}

impl GlassLook {
    pub(super) fn now(motion: Motion, cx: &App) -> GlassLook {
        /// How far (radians) it leans at most, and how often it sways while it wobbles.
        const LEAN: f32 = 0.11;
        const SWAYS: f32 = 5.0;
        let lean =
            clockwork::thirst(cx).filter(|_| !motion.transitions_off()).and_then(wobbles_for).map_or(0.0, |since| {
                let part = since.as_secs_f32() / WOBBLE.as_secs_f32();
                LEAN * (1.0 - part) * (part * SWAYS * TAU).sin()
            });
        GlassLook { level: clockwork::water(cx).level(), lean }
    }

    pub(super) fn objects(self) -> [Object; 3] {
        /// The radius of the foot and of the rim, the height, how thick the wall is, and where the water starts and
        /// stands in the full glass (meters).
        const FOOT: f32 = 0.028;
        const RIM: f32 = 0.035;
        const HEIGHT: f32 = 0.118;
        const WALL: f32 = 0.0016;
        const GROUND: f32 = 0.008;
        const FULL: f32 = 0.1;
        const SIDES: usize = 48;
        const GLASS: Rgba = hex(0xD3DEDF);
        const WATER: Rgba = hex(0x9FC4D2);
        let radius = |height: f32| FOOT + (RIM - FOOT) * height / HEIGHT;
        let level = GROUND + (FULL - GROUND) * self.level;
        let (outer, inner) = (radius(level), radius(level) - WALL);
        // A point given twice makes an edge.
        let body = [(0.0, 0.0), (FOOT, 0.0), (FOOT, 0.0), (outer, level)];
        let wall =
            [(outer, level), (RIM, HEIGHT), (RIM, HEIGHT), (RIM - WALL, HEIGHT), (RIM - WALL, HEIGHT), (inner, level)];
        let surface = [(inner, level), (0.0, level)];
        // It leans over the edge of its foot.
        let edge = Vec3::X * FOOT * self.lean.signum();
        let placement = Affine3A::from_translation(PLACE + edge)
            * Affine3A::from_quat(Quat::from_rotation_z(-self.lean))
            * Affine3A::from_translation(-edge);
        let part = |outline: &[(f32, f32)], color: Rgba| Object {
            mesh: turned_mesh(outline, SIDES),
            material: Material {
                roughness: 0.08,
                coat: Some(Coat { strength: 1.0, roughness: 0.03 }),
                sides: Sides::Both,
                ..Material::matte(linear(color))
            },
            placement,
        };
        let is_empty = self.level == 0.0;
        let water = if is_empty { GLASS } else { WATER };
        [part(&body, water), part(&wall, GLASS), part(&surface, water)]
    }
}

/// How long it has wobbled this time, `since` the user should have drunk; `None` while it stands still.
fn wobbles_for(since: Duration) -> Option<Duration> {
    let phase = Duration::from_millis((since.as_millis() % EVERY.as_millis()) as u64);
    (phase < WOBBLE).then_some(phase)
}

/// How long it stays as it is without a sip; `None` for good.
pub(super) fn lasts(motion: Motion, cx: &App) -> Option<Duration> {
    if motion.transitions_off() {
        return None;
    }
    let Some(since) = clockwork::thirst(cx) else {
        return Some(clockwork::thirsty_at(cx)?.saturating_duration_since(Instant::now()));
    };
    Some(match wobbles_for(since) {
        Some(_) => FRAME,
        None => EVERY - Duration::from_millis((since.as_millis() % EVERY.as_millis()) as u64),
    })
}
