//! How far apart the towers stand ([`Pitch`]) and what follows from it: a tower's width, the extra room of a jump over
//! empty units, the length of a whole skyline ([`Shape::length`]) and the pitch that makes it so long
//! ([`Shape::pitch_over`]). Up to [`Pitch::SPREAD`] the towers and the space between them grow together; beyond it only
//! the towers do, so zooming in farther gives its room to what the towers show.

use super::Shape;
use super::unit::TimeUnit;

/// The distance between two neighboring towers along the axis, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) struct Pitch(f32);

impl Pitch {
    /// Where nothing else decides it.
    pub(crate) const START: Pitch = Pitch(22.0);
    /// The least; below it the next coarser unit takes over.
    pub(crate) const LEAST: Pitch = Pitch(5.0);
    /// The least the automatic unit spreads its towers at: a finer unit needing less does not fit the view.
    pub(crate) const COMFORT: Pitch = Pitch(14.0);
    /// The most a skyline spreads over the view by itself, and where the space between the towers stops growing.
    pub(crate) const SPREAD: Pitch = Pitch(90.0);

    /// A tower's width as a share of the pitch while the space grows along, and its least width in pixels.
    const BAR_SHARE: f32 = 0.58;
    const BAR_MIN: f32 = 2.0;
    /// Extra space where empty units are skipped, as a share of the pitch while the space grows along.
    const JUMP_SHARE: f32 = 0.7;

    pub(crate) const fn px(self) -> f32 {
        self.0
    }

    /// The part of it the space between the towers grows with.
    const fn spacing(self) -> f32 {
        self.0.min(Self::SPREAD.0)
    }

    /// The width of a tower in pixels.
    pub(crate) const fn bar(self) -> f32 {
        (self.0 - self.spacing() * (1.0 - Self::BAR_SHARE)).max(Self::BAR_MIN)
    }

    /// The extra space of a jump over empty units in pixels.
    pub(crate) const fn jump(self) -> f32 {
        self.spacing() * Self::JUMP_SHARE
    }

    /// The pitch `factor` times as wide.
    pub(crate) fn times(self, factor: f32) -> Pitch {
        Pitch(self.0 * factor)
    }

    /// The pitch at the share `k` (0…1) of the way to `to`, each step growing by the same factor.
    pub(crate) fn toward(self, to: Pitch, k: f32) -> Pitch {
        self.times((to.0 / self.0).powf(k))
    }

    /// The pitch held between `least` and `most`.
    pub(crate) fn within(self, least: Pitch, most: Pitch) -> Pitch {
        Pitch(self.0.clamp(least.0, most.0))
    }
}

impl TimeUnit {
    /// The widest its towers stand apart; beyond it the next finer unit takes over. Days get wide enough to show
    /// their items side by side before they part into hours, and hours, which nothing follows, the widest.
    pub(crate) fn widest(self) -> Pitch {
        match self {
            TimeUnit::Years | TimeUnit::Months => Pitch::SPREAD,
            TimeUnit::Days => Pitch(360.0),
            TimeUnit::Hours => Pitch(960.0),
        }
    }
}

impl Shape {
    /// The length of its skyline along the axis at `pitch`, in pixels.
    pub(crate) fn length(&self, pitch: Pitch) -> f32 {
        self.towers.max(1) as f32 * pitch.px() + self.jumps as f32 * pitch.jump()
    }

    /// The pitch that makes its skyline `length` pixels long.
    pub(crate) fn pitch_over(&self, length: f32) -> Pitch {
        let (towers, jumps) = (self.towers.max(1) as f32, self.jumps as f32);
        let even = Pitch(length / (towers + jumps * Pitch::JUMP_SHARE));
        // Wider than that the jumps keep their size and the towers share the rest.
        if even <= Pitch::SPREAD { even } else { Pitch((length - jumps * Pitch::SPREAD.jump()) / towers) }
    }
}
