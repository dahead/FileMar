//! The moving bars of the spectrum ([`Meter`]), without UI: each bar follows the sound up almost at once and falls
//! back at a steady pace, and a cap stays for a moment at the highest place it reached before it sinks too. Time
//! based, so the bars move alike at every frame rate.

use filemar_audio::spectrum::Spectrum;

/// How fast a bar rises: the seconds it takes for most of the way.
const RISE: f32 = 0.02;
/// How far a bar falls in a second, in full bars.
const FALL: f32 = 1.8;
/// The seconds a cap stays where it is, and how far it sinks in a second after that.
const CAP_HOLD: f32 = 0.45;
const CAP_FALL: f32 = 0.7;

/// One bar and its cap, from 0 (empty) to 1 (full).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Bar {
    pub(crate) level: f32,
    pub(crate) cap: f32,
    /// The seconds the cap still stays.
    hold: f32,
}

impl Bar {
    fn follow(&mut self, sound: f32, passed: f32) {
        if sound > self.level {
            self.level += (sound - self.level) * (1.0 - (-passed / RISE).exp());
        } else {
            self.level = (self.level - FALL * passed).max(sound);
        }
        // The time left of this step once the hold is over.
        let sinking = (passed - self.hold).max(0.0);
        self.hold = (self.hold - passed).max(0.0);
        self.cap = (self.cap - CAP_FALL * sinking).max(0.0);
        if self.level >= self.cap {
            (self.cap, self.hold) = (self.level, CAP_HOLD);
        }
    }
}

/// The bars of the track in the player.
#[derive(Debug, Default)]
pub(crate) struct Meter {
    bars: Vec<Bar>,
    /// When the bars last moved, on the animation clock.
    moved: f64,
}

impl Meter {
    /// Moves the bars towards `spectrum` at time `now`; a spectrum of another width starts them anew.
    pub(crate) fn follow(&mut self, spectrum: &Spectrum, now: f64) -> &[Bar] {
        let levels = spectrum.levels();
        if self.bars.len() != levels.len() {
            self.bars = vec![Bar::default(); levels.len()];
        }
        let passed = (now - self.moved).max(0.0) as f32;
        self.moved = now;
        for (bar, &sound) in self.bars.iter_mut().zip(levels) {
            bar.follow(sound, passed);
        }
        &self.bars
    }

    /// Whether a bar or a cap has not come to rest at the bottom yet.
    pub(crate) fn is_up(&self) -> bool {
        self.bars.iter().any(|bar| bar.cap > 0.0)
    }
}
