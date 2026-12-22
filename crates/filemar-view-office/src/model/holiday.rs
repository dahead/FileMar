//! Public holidays without a network: [`HolidayRegion`] says where the user lives, [`Holiday`] is what a day is there.

use chrono::{Datelike, Weekday};
use filemar_fs::day::{Day, Year};
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};

/// Whose public holidays the calendar shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HolidayRegion {
    /// None are shown.
    Nowhere,
    /// Those of all of Germany.
    Germany,
    BadenWuerttemberg,
    Bavaria,
    Berlin,
    Brandenburg,
    Bremen,
    Hamburg,
    Hesse,
    MecklenburgVorpommern,
    LowerSaxony,
    NorthRhineWestphalia,
    RhinelandPalatinate,
    Saarland,
    Saxony,
    SaxonyAnhalt,
    SchleswigHolstein,
    Thuringia,
}

impl Choice for HolidayRegion {
    const ALL: &'static [HolidayRegion] = &[
        HolidayRegion::Nowhere,
        HolidayRegion::Germany,
        HolidayRegion::BadenWuerttemberg,
        HolidayRegion::Bavaria,
        HolidayRegion::Berlin,
        HolidayRegion::Brandenburg,
        HolidayRegion::Bremen,
        HolidayRegion::Hamburg,
        HolidayRegion::Hesse,
        HolidayRegion::MecklenburgVorpommern,
        HolidayRegion::LowerSaxony,
        HolidayRegion::NorthRhineWestphalia,
        HolidayRegion::RhinelandPalatinate,
        HolidayRegion::Saarland,
        HolidayRegion::Saxony,
        HolidayRegion::SaxonyAnhalt,
        HolidayRegion::SchleswigHolstein,
        HolidayRegion::Thuringia,
    ];

    fn label(self) -> &'static str {
        match self {
            HolidayRegion::Nowhere => tr_mark!("office.region_none"),
            HolidayRegion::Germany => tr_mark!("office.region_germany"),
            HolidayRegion::BadenWuerttemberg => tr_mark!("office.region_bw"),
            HolidayRegion::Bavaria => tr_mark!("office.region_by"),
            HolidayRegion::Berlin => tr_mark!("office.region_be"),
            HolidayRegion::Brandenburg => tr_mark!("office.region_bb"),
            HolidayRegion::Bremen => tr_mark!("office.region_hb"),
            HolidayRegion::Hamburg => tr_mark!("office.region_hh"),
            HolidayRegion::Hesse => tr_mark!("office.region_he"),
            HolidayRegion::MecklenburgVorpommern => tr_mark!("office.region_mv"),
            HolidayRegion::LowerSaxony => tr_mark!("office.region_ni"),
            HolidayRegion::NorthRhineWestphalia => tr_mark!("office.region_nw"),
            HolidayRegion::RhinelandPalatinate => tr_mark!("office.region_rp"),
            HolidayRegion::Saarland => tr_mark!("office.region_sl"),
            HolidayRegion::Saxony => tr_mark!("office.region_sn"),
            HolidayRegion::SaxonyAnhalt => tr_mark!("office.region_st"),
            HolidayRegion::SchleswigHolstein => tr_mark!("office.region_sh"),
            HolidayRegion::Thuringia => tr_mark!("office.region_th"),
        }
    }
}

impl HolidayRegion {
    /// The public holiday `day` is here.
    pub fn holiday(self, day: Day) -> Option<Holiday> {
        Holiday::ALL.iter().copied().find(|holiday| holiday.is_kept_in(self) && holiday.day(day.year()) == Some(day))
    }
}

/// A public holiday of Germany or some of its states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holiday {
    NewYear,
    Epiphany,
    WomensDay,
    GoodFriday,
    EasterMonday,
    LabourDay,
    Ascension,
    WhitMonday,
    CorpusChristi,
    Assumption,
    ChildrensDay,
    GermanUnity,
    Reformation,
    AllSaints,
    Repentance,
    Christmas,
    BoxingDay,
}

impl Holiday {
    const ALL: &'static [Holiday] = &[
        Holiday::NewYear,
        Holiday::Epiphany,
        Holiday::WomensDay,
        Holiday::GoodFriday,
        Holiday::EasterMonday,
        Holiday::LabourDay,
        Holiday::Ascension,
        Holiday::WhitMonday,
        Holiday::CorpusChristi,
        Holiday::Assumption,
        Holiday::ChildrensDay,
        Holiday::GermanUnity,
        Holiday::Reformation,
        Holiday::AllSaints,
        Holiday::Repentance,
        Holiday::Christmas,
        Holiday::BoxingDay,
    ];

    /// Its name, a message id.
    pub fn label(self) -> &'static str {
        match self {
            Holiday::NewYear => tr_mark!("office.holiday_new_year"),
            Holiday::Epiphany => tr_mark!("office.holiday_epiphany"),
            Holiday::WomensDay => tr_mark!("office.holiday_womens_day"),
            Holiday::GoodFriday => tr_mark!("office.holiday_good_friday"),
            Holiday::EasterMonday => tr_mark!("office.holiday_easter_monday"),
            Holiday::LabourDay => tr_mark!("office.holiday_labour_day"),
            Holiday::Ascension => tr_mark!("office.holiday_ascension"),
            Holiday::WhitMonday => tr_mark!("office.holiday_whit_monday"),
            Holiday::CorpusChristi => tr_mark!("office.holiday_corpus_christi"),
            Holiday::Assumption => tr_mark!("office.holiday_assumption"),
            Holiday::ChildrensDay => tr_mark!("office.holiday_childrens_day"),
            Holiday::GermanUnity => tr_mark!("office.holiday_german_unity"),
            Holiday::Reformation => tr_mark!("office.holiday_reformation"),
            Holiday::AllSaints => tr_mark!("office.holiday_all_saints"),
            Holiday::Repentance => tr_mark!("office.holiday_repentance"),
            Holiday::Christmas => tr_mark!("office.holiday_christmas"),
            Holiday::BoxingDay => tr_mark!("office.holiday_boxing_day"),
        }
    }

    fn is_kept_in(self, region: HolidayRegion) -> bool {
        use HolidayRegion::*;
        if region == Nowhere {
            return false;
        }
        match self {
            Holiday::NewYear
            | Holiday::GoodFriday
            | Holiday::EasterMonday
            | Holiday::LabourDay
            | Holiday::Ascension
            | Holiday::WhitMonday
            | Holiday::GermanUnity
            | Holiday::Christmas
            | Holiday::BoxingDay => true,
            Holiday::Epiphany => matches!(region, BadenWuerttemberg | Bavaria | SaxonyAnhalt),
            Holiday::WomensDay => matches!(region, Berlin | MecklenburgVorpommern),
            Holiday::CorpusChristi => matches!(
                region,
                BadenWuerttemberg | Bavaria | Hesse | NorthRhineWestphalia | RhinelandPalatinate | Saarland
            ),
            Holiday::Assumption => region == Saarland,
            Holiday::ChildrensDay => region == Thuringia,
            Holiday::Reformation => matches!(
                region,
                Brandenburg
                    | Bremen
                    | Hamburg
                    | MecklenburgVorpommern
                    | LowerSaxony
                    | Saxony
                    | SaxonyAnhalt
                    | SchleswigHolstein
                    | Thuringia
            ),
            Holiday::AllSaints => {
                matches!(region, BadenWuerttemberg | Bavaria | NorthRhineWestphalia | RhinelandPalatinate | Saarland)
            }
            Holiday::Repentance => region == Saxony,
        }
    }

    /// The day it falls on in `year`.
    fn day(self, year: Year) -> Option<Day> {
        let fixed = |month: u32, day: i32| Some(year.month_start(month - 1)?.plus(day - 1));
        let from_easter = |days: i32| Some(easter(year)?.plus(days));
        match self {
            Holiday::NewYear => fixed(1, 1),
            Holiday::Epiphany => fixed(1, 6),
            Holiday::WomensDay => fixed(3, 8),
            Holiday::GoodFriday => from_easter(-2),
            Holiday::EasterMonday => from_easter(1),
            Holiday::LabourDay => fixed(5, 1),
            Holiday::Ascension => from_easter(39),
            Holiday::WhitMonday => from_easter(50),
            Holiday::CorpusChristi => from_easter(60),
            Holiday::Assumption => fixed(8, 15),
            Holiday::ChildrensDay => fixed(9, 20),
            Holiday::GermanUnity => fixed(10, 3),
            Holiday::Reformation => fixed(10, 31),
            Holiday::AllSaints => fixed(11, 1),
            // The Wednesday before 23 November.
            Holiday::Repentance => {
                let before = fixed(11, 22)?;
                Some(before.plus(-(before.date().weekday().days_since(Weekday::Wed) as i32)))
            }
            Holiday::Christmas => fixed(12, 25),
            Holiday::BoxingDay => fixed(12, 26),
        }
    }
}

/// Easter Sunday of `year` (the Gregorian rule in the form of Meeus, Jones and Butcher).
fn easter(year: Year) -> Option<Day> {
    let y = year.number();
    let (a, b, c) = (y % 19, y / 100, y % 100);
    let (d, e) = (b / 4, b % 4);
    let g = (b - (b + 8) / 25 + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    Some(year.month_start((n / 31 - 1) as u32)?.plus(n % 31))
}
