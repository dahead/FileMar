//! How a cup or glass is lifted to the mouth and tilted for a sip ([`Lift`]; not with "Reduce motion").

use filemar_ui_base::anim::Motion;
use gpui::space::glam::{Affine3A, Vec3};
use std::f32::consts::PI;
use std::time::Duration;

/// How long a sip takes.
pub(crate) const SIP: Duration = Duration::from_millis(900);
/// A frame of it.
const FRAME: Duration = Duration::from_millis(33);

/// How far a vessel is on the way to the mouth: from 0 (it stands on the desk) to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lift(f32);

impl Lift {
    /// The lift so long after the last sip was begun; `None`: nobody drank yet.
    pub(super) fn now(since_sip: Option<Duration>, motion: Motion) -> Lift {
        let since = since_sip.filter(|since| *since < SIP && !motion.transitions_off());
        Lift(since.map_or(0.0, |since| (since.as_secs_f32() / SIP.as_secs_f32() * PI).sin()))
    }

    pub(super) fn is_on_desk(self) -> bool {
        self.0 == 0.0
    }

    /// Where a vessel is that stands at `stands` on the desk. However that is turned, the user drinks from their side.
    pub(super) fn placement(self, stands: Affine3A) -> Affine3A {
        /// Where it is at the mouth as seen from its place, and how far (radians) it is tilted to the user there.
        const MOUTH: Vec3 = Vec3::new(0.0, 0.17, 0.26);
        const TILT: f32 = 0.75;
        let turned = Affine3A { matrix3: stands.matrix3, ..Affine3A::IDENTITY };
        Affine3A::from_translation(Vec3::from(stands.translation) + MOUTH * self.0)
            * Affine3A::from_rotation_x(TILT * self.0)
            * turned
    }

    /// How long it stays as it is; `None` until the next sip.
    pub(super) fn lasts(self) -> Option<Duration> {
        (!self.is_on_desk()).then_some(FRAME)
    }
}
