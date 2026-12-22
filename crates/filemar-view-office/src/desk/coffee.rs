//! The cup of coffee on the desk: how full it is, how it is lifted for a sip, and the steam over it, which moves as long
//! as the coffee is hot (with "Reduce motion" it stands still).

use super::on_table;
use crate::clockwork;
use crate::model::DeskSpot;
use filemar_ui_base::anim::{self, Motion};
use filemar_ui_base::geom::{V2, v2};
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{Body, LinearRgb, Material, Mesh, Object, Opacity, Picture, Sheet, Sides};
use gpui::{AnyElement, App, Bounds, BoxShadow, Corners, IntoElement as _, Styled as _, canvas, hsla, point, px, size};
use std::f32::consts::PI;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// How far (radians) the cup is turned.
const TURN: f32 = -0.45;
/// The height of the coffee's surface in the empty cup and how much a full one has over it, in meters.
const GROUND: f32 = 0.016;
const DEPTH: f32 = 0.062;

/// How long a sip takes.
const SIP: Duration = Duration::from_millis(900);
/// A frame of the sip, and of the steam, which is slow.
const FRAME: Duration = Duration::from_millis(33);
const STEAM_FRAME: Duration = Duration::from_millis(66);
/// Steam that stands still only gets less.
const STILL_FRAME: Duration = Duration::from_secs(5);

/// The size of the steam in meters and the pixels it is laid out in.
const STEAM: V2 = v2(0.17, 0.3);
pub(super) const STEAM_PIXELS: V2 = v2(170.0, 300.0);

/// How far the steam's picture is turned to the user, in steps, so that not every step of theirs moves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Facing(i8);

impl Facing {
    const STEP: f32 = 0.2;

    fn towards(eye: Vec3, from: Vec3) -> Facing {
        Facing(((eye.x - from.x).atan2(eye.z - from.z) / Self::STEP).round() as i8)
    }

    fn turn(self) -> Affine3A {
        Affine3A::from_rotation_y(f32::from(self.0) * Self::STEP)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CupLook {
    spot: DeskSpot,
    /// 0 (empty) to 1.
    level: f32,
    /// How far it is on the way to the mouth, 0 to 1.
    lift: f32,
    /// `None`: nothing steams.
    steam: Option<Facing>,
}

/// How far the cup is lifted at the moment.
fn lift(motion: Motion, cx: &App) -> f32 {
    let since = clockwork::coffee(cx).since_sip(Instant::now()).filter(|since| *since < SIP);
    let since = since.filter(|_| !motion.transitions_off());
    since.map_or(0.0, |since| (since.as_secs_f32() / SIP.as_secs_f32() * PI).sin())
}

fn warmth(cx: &App) -> f32 {
    clockwork::coffee(cx).warmth(Instant::now())
}

impl CupLook {
    pub(super) fn now(spot: DeskSpot, eye: Vec3, motion: Motion, cx: &App) -> CupLook {
        let lift = lift(motion, cx);
        let steams = lift == 0.0 && warmth(cx) > 0.0;
        CupLook {
            spot,
            level: clockwork::coffee(cx).level(),
            lift,
            steam: steams.then(|| Facing::towards(eye, on_table(spot))),
        }
    }

    pub(crate) fn placement(&self) -> Affine3A {
        /// Where the cup is at the mouth as seen from its place, and how far (radians) it is tilted there.
        const MOUTH: Vec3 = Vec3::new(0.0, 0.17, 0.26);
        const TILT: f32 = 0.75;
        Affine3A::from_translation(on_table(self.spot) + MOUTH * self.lift)
            * Affine3A::from_rotation_x(TILT * self.lift)
            * Affine3A::from_rotation_y(TURN)
    }

    /// Where the coffee's surface is, if there is any.
    pub(crate) fn surface(&self) -> Option<Affine3A> {
        (self.level > 0.0).then(|| self.placement() * Affine3A::from_translation(Vec3::Y * self.height()))
    }

    fn height(&self) -> f32 {
        GROUND + DEPTH * self.level
    }

    pub(super) fn steam(&self, sheet: Sheet) -> Option<Object> {
        static SHAPE: LazyLock<Mesh> =
            LazyLock::new(|| Mesh::rectangle(STEAM.x, STEAM.y).expect("the steam has a size"));
        /// Its lower edge lies a little below the coffee, where it is not yet to be seen.
        const BELOW: f32 = 0.002;
        let middle = on_table(self.spot) + Vec3::Y * (self.height() + STEAM.y / 2.0 - BELOW);
        Some(Object {
            mesh: SHAPE.clone(),
            material: Material {
                body: Body::Haze(Opacity::FULL),
                picture: Some(Picture::Sheet(sheet)),
                sides: Sides::Both,
                throws_shadow: false,
                ..Material::matte(LinearRgb::WHITE)
            },
            placement: Affine3A::from_translation(middle) * self.steam?.turn(),
        })
    }
}

/// How long the cup stays as it looks now; `None` for good.
pub(super) fn lasts(motion: Motion, cx: &App) -> Option<Duration> {
    if lift(motion, cx) > 0.0 {
        return Some(FRAME);
    }
    (warmth(cx) > 0.0).then_some(if motion.transitions_off() { STILL_FRAME } else { STEAM_FRAME })
}

/// The steam's picture: soft wisps that curl more the higher they rise.
pub(super) fn steam_element(motion: Motion, cx: &App) -> AnyElement {
    /// The moment at which steam that stands still is shown.
    const STILL: f64 = 3.0;
    /// The time (seconds) after which the picture may jump unseen: longer than coffee is hot.
    const LAP: f64 = 3600.0;
    let warmth = warmth(cx);
    let time = if motion.transitions_off() { STILL } else { anim::now() % LAP } as f32;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for puff in puffs(time) {
                let middle = bounds.origin + point(px(puff.at.x), px(puff.at.y));
                // What is seen is the soft edge around a point.
                let color = hsla(0.0, 0.0, 1.0, puff.strength * warmth);
                let shadow = BoxShadow {
                    color,
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px(puff.radius * 0.6),
                    spread_radius: px(0.0),
                    inset: false,
                };
                let extent = size(px(puff.radius), px(puff.radius * 1.4));
                let round = Corners::all(px(puff.radius / 2.0));
                window.paint_drop_shadows(Bounds::centered_at(middle, extent), round, &[shadow]);
            }
        },
    )
    .size_full()
    .into_any_element()
}

/// A soft piece of a wisp, in the pixels of the steam's picture.
struct Puff {
    at: V2,
    radius: f32,
    strength: f32,
}

fn puffs(time: f32) -> impl Iterator<Item = Puff> {
    /// For each wisp: how far from the middle it rises, how fast it curls, and how strong it is.
    const WISPS: [(f32, f32, f32); 3] = [(-13.0, 1.1, 0.8), (2.0, 1.5, 1.0), (15.0, 0.9, 0.7)];
    const PIECES: usize = 26;
    const STRENGTH: f32 = 0.7;
    let puff = move |(wisp, piece): (usize, usize)| {
        let (aside, speed, strong) = WISPS[wisp];
        let up = (piece as f32 + 0.5) / PIECES as f32;
        let phase = wisp as f32 * 2.1;
        let curl = (up * 7.0 - time * speed + phase).sin() + 0.5 * (up * 13.0 - time * speed * 1.7 + phase * 3.0).sin();
        // Now and then a wisp gets thin.
        let breath = 0.65 + 0.35 * (up * 5.0 - time * 0.8 * speed + phase * 5.0).sin();
        let fade = (up / 0.12).min(1.0) * (1.0 - ((up - 0.3) / 0.7).max(0.0)).powi(2);
        let x = STEAM_PIXELS.x / 2.0 + aside * (1.0 + up * 0.6) + curl * 22.0 * up;
        Puff {
            at: v2(x, STEAM_PIXELS.y * (1.0 - up)),
            radius: 9.0 + 20.0 * up,
            strength: STRENGTH * strong * breath * fade,
        }
    };
    (0..WISPS.len()).flat_map(|wisp| (0..PIECES).map(move |piece| (wisp, piece))).map(puff)
}
