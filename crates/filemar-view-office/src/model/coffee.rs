//! The cup of coffee ([`CoffeeCup`]), which steams as long as it is hot.

use super::Draught;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct CoffeeCup {
    /// The sips left in it.
    sips: u8,
    poured: Instant,
    /// When the user last drank from it.
    sipped: Option<Instant>,
}

impl CoffeeCup {
    const FULL: u8 = 10;
    /// How long fresh coffee is hot, and how long before that ends the steam gets less.
    const HOT: Duration = Duration::from_secs(15 * 60);
    const COOLING: Duration = Duration::from_secs(3 * 60);

    pub fn fresh(now: Instant) -> CoffeeCup {
        CoffeeCup { sips: Self::FULL, poured: now, sipped: None }
    }

    /// Takes a sip, or fills the empty cup with fresh coffee.
    pub fn drink(&mut self, now: Instant) -> Draught {
        let (cup, draught) = match self.sips.checked_sub(1) {
            Some(left) => (CoffeeCup { sips: left, sipped: Some(now), ..*self }, Draught::Sip),
            None => (CoffeeCup::fresh(now), Draught::Filling),
        };
        *self = cup;
        draught
    }

    /// How full it is, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from(self.sips) / f32::from(Self::FULL)
    }

    /// How much it steams, from 1 (fresh) to 0 (cold or empty).
    pub fn warmth(&self, now: Instant) -> f32 {
        if self.sips == 0 {
            return 0.0;
        }
        let left = (self.poured + Self::HOT).saturating_duration_since(now);
        (left.as_secs_f32() / Self::COOLING.as_secs_f32()).min(1.0)
    }

    /// How long ago the last sip was taken.
    pub fn since_sip(&self, now: Instant) -> Option<Duration> {
        self.sipped.map(|at| now.saturating_duration_since(at))
    }
}
