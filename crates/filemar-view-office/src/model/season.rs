//! The [`Season`] outside the window, and whether it is that of the date or one the user wants ([`SeasonChoice`]).

use chrono::Datelike as _;
use filemar_fs::day::Day;
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    /// The season `day` is in where filemar's office stands, in the north. As for the weather, each begins with a month.
    pub fn on(day: Day) -> Season {
        match day.date().month() {
            3..=5 => Season::Spring,
            6..=8 => Season::Summer,
            9..=11 => Season::Autumn,
            _ => Season::Winter,
        }
    }
}

/// Which season is seen outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeasonChoice {
    /// That of the date.
    #[default]
    Automatic,
    /// Always this one.
    Fixed(Season),
}

impl SeasonChoice {
    /// The season seen on `day`.
    pub fn season(self, day: Day) -> Season {
        match self {
            SeasonChoice::Automatic => Season::on(day),
            SeasonChoice::Fixed(season) => season,
        }
    }

    /// The next one in the order they are offered in, after the last one the first.
    #[must_use]
    pub fn next(self) -> SeasonChoice {
        let after = Self::ALL.iter().skip_while(|choice| **choice != self).nth(1);
        after.copied().unwrap_or_default()
    }
}

impl Choice for SeasonChoice {
    const ALL: &'static [SeasonChoice] = &[
        SeasonChoice::Automatic,
        SeasonChoice::Fixed(Season::Spring),
        SeasonChoice::Fixed(Season::Summer),
        SeasonChoice::Fixed(Season::Autumn),
        SeasonChoice::Fixed(Season::Winter),
    ];

    fn label(self) -> &'static str {
        match self {
            SeasonChoice::Automatic => tr_mark!("office.season_automatic"),
            SeasonChoice::Fixed(Season::Spring) => tr_mark!("office.season_spring"),
            SeasonChoice::Fixed(Season::Summer) => tr_mark!("office.season_summer"),
            SeasonChoice::Fixed(Season::Autumn) => tr_mark!("office.season_autumn"),
            SeasonChoice::Fixed(Season::Winter) => tr_mark!("office.season_winter"),
        }
    }
}
