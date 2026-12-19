//! The bell over each file: a jump straight up from the file's own pedestal rings it, and ringing toggles the file
//! in the selection. The bells are hidden until the user shows them ([`Bells`]); hidden ones never ring. It hangs so high that only a nearly full jump reaches it, and it rings only for a jump that
//! started on the file's own floor and slot, while the character moves sideways no faster than [`STILL`] and is
//! under the bell. Every jump of walking or running from pedestal to pedestal moves sideways much faster (or meets a
//! pedestal's side away from the bell), so crossing a level never rings one; the reachability check (`reach`)
//! verifies this for every level it is given.

use super::body::{Body, HALF_W, JUMP_HEIGHT};
use super::level::{Level, Object, ObjectIx};

/// The bell's bottom above its file's floor, and its height (tiles): a jump has to rise 4 of the 4.3 tiles.
pub(crate) const RISE: f32 = 5.0;
pub(crate) const SIZE: f32 = 0.75;
/// How far the character's head (the antenna's bulb) is above its feet.
pub(super) const HEAD: f32 = 1.0;
/// How far from the bell's middle the head may be, and the most sideways speed (tiles per second) of a ring.
pub(crate) const HALF: f32 = 0.45;
pub(super) const STILL: f32 = 1.5;

/// The bell's bottom over object `o`.
pub(super) fn bottom(o: &Object) -> f32 {
    o.y - RISE
}

/// Whether a full jump from a file's floor reaches its bell at all (the constants above fit together).
pub(super) const fn reachable() -> bool {
    JUMP_HEIGHT + HEAD > RISE && HALF > 0.0 && HALF < super::level::FILE_W / 2.0 - HALF_W
}

/// Whether the bells over the files are there. Hidden ones are not drawn and never ring; the view starts with
/// them hidden every time it is entered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Bells {
    #[default]
    Hidden,
    Shown,
}

impl Bells {
    /// The other state: hidden bells are shown, shown ones hidden.
    pub(crate) fn toggled(self) -> Bells {
        match self {
            Bells::Hidden => Bells::Shown,
            Bells::Shown => Bells::Hidden,
        }
    }

    /// The object whose bell the step that moved `body` from feet height `y_before` rang: none while hidden.
    pub(crate) fn rung(self, level: &Level, y_before: f32, body: &Body) -> Option<ObjectIx> {
        match self {
            Bells::Hidden => None,
            Bells::Shown => rung(level, y_before, body),
        }
    }
}

/// The object whose bell the step that moved `body` from feet height `y_before` rang, if any (whether the bells
/// are shown aside: the reachability check asks this of every level).
pub(super) fn rung(level: &Level, y_before: f32, body: &Body) -> Option<ObjectIx> {
    let from = body.takeoff()?;
    let k = level.object_at(from.x, from.y)?;
    let o = &level[k];
    let b = bottom(o);
    let (head_before, head) = (y_before - HEAD, body.y() - HEAD);
    let crossed = head_before > b && head <= b;
    (crossed && (body.x() - o.x).abs() <= HALF && body.vx().abs() <= STILL).then_some(k)
}
