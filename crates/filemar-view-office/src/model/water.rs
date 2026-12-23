//! The glass of water ([`WaterGlass`]) that reminds the user to drink ([`DrinkReminder`]).

use super::Draught;
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// How long the user may go without a sip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrinkReminder {
    Never,
    HalfHour,
    #[default]
    Hour,
    TwoHours,
}

impl Choice for DrinkReminder {
    const ALL: &'static [DrinkReminder] =
        &[DrinkReminder::HalfHour, DrinkReminder::Hour, DrinkReminder::TwoHours, DrinkReminder::Never];

    fn label(self) -> &'static str {
        match self {
            DrinkReminder::Never => tr_mark!("office.drink_never"),
            DrinkReminder::HalfHour => tr_mark!("office.drink_half_hour"),
            DrinkReminder::Hour => tr_mark!("office.drink_hour"),
            DrinkReminder::TwoHours => tr_mark!("office.drink_two_hours"),
        }
    }
}

impl DrinkReminder {
    fn wait(self) -> Option<Duration> {
        const MINUTE: Duration = Duration::from_secs(60);
        match self {
            DrinkReminder::Never => None,
            DrinkReminder::HalfHour => Some(30 * MINUTE),
            DrinkReminder::Hour => Some(60 * MINUTE),
            DrinkReminder::TwoHours => Some(120 * MINUTE),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WaterGlass {
    /// The sips left in it.
    sips: u8,
    /// When the user last drank or filled it.
    drunk: Instant,
    /// When the user last took a sip from what is in it.
    sipped: Option<Instant>,
}

impl WaterGlass {
    const FULL: u8 = 10;

    pub fn full(now: Instant) -> WaterGlass {
        WaterGlass { sips: Self::FULL, drunk: now, sipped: None }
    }

    /// Takes a sip, or fills the empty glass.
    pub fn drink(&mut self, now: Instant) -> Draught {
        let (glass, draught) = match self.sips.checked_sub(1) {
            Some(left) => (WaterGlass { sips: left, drunk: now, sipped: Some(now) }, Draught::Sip),
            None => (WaterGlass::full(now), Draught::Filling),
        };
        *self = glass;
        draught
    }

    /// How full it is, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from(self.sips) / f32::from(Self::FULL)
    }

    /// How long ago the last sip was taken.
    pub fn since_sip(&self, now: Instant) -> Option<Duration> {
        self.sipped.map(|at| now.saturating_duration_since(at))
    }

    /// When the user should drink again.
    pub fn reminds_at(&self, reminder: DrinkReminder) -> Option<Instant> {
        Some(self.drunk + reminder.wait()?)
    }
}
