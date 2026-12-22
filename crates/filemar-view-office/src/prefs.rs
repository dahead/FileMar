//! What the user set up for the office ([`OfficePrefs`]): its section of the settings with the working hours, the
//! timer's times, the sounds, the reminder to drink, the search for suggestions and where things stand on the desk, and its rows on the settings page.

use crate::SPEC;
use crate::dates::weekday_name;
use crate::model::{
    Arrangement, DrinkReminder, FreeDays, HolidayRegion, Purpose, Rhythm, SearchInterval, SearchPlaces, WeekStart,
    WorkDay, WorkingHours,
};
use filemar_audio::sound::Sound;
use filemar_core::view_sections::{Section, ViewSections};
use filemar_i18n::{t, tr_mark};
use filemar_view::settings_rows::{SettingsRows, SettingsSpec, choice_of};
use serde::{Deserialize, Serialize};

pub(crate) const PREFS: Section<OfficePrefs> = Section::new(SPEC.id);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct OfficePrefs {
    pub(crate) free_days: FreeDays,
    pub(crate) hours: WorkingHours,
    /// The timer's times, and what it ran for last.
    pub(crate) rhythm: Rhythm,
    pub(crate) purpose: Purpose,
    pub(crate) sounds: Sounds,
    pub(crate) drinking: DrinkReminder,
    /// Where and how often filemar looks for what it could suggest.
    #[serde(skip_serializing_if = "SearchPlaces::are_usual")]
    pub(crate) search_places: SearchPlaces,
    pub(crate) search_interval: SearchInterval,
    /// Where the user put the things in the room.
    pub(crate) desk: Arrangement,
}

/// Whether the things in the office are heard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Sounds {
    #[default]
    On,
    Off,
}

impl Sounds {
    #[must_use]
    pub(crate) fn switched(self) -> Sounds {
        match self {
            Sounds::On => Sounds::Off,
            Sounds::Off => Sounds::On,
        }
    }

    pub(crate) fn play(self, sound: Sound) {
        match self {
            Sounds::On => sound.play(),
            Sounds::Off => {}
        }
    }
}

pub(crate) const SETTINGS: SettingsSpec = SettingsSpec { page, keys: None };

/// Its section of the Special views page.
fn page(r: &mut dyn SettingsRows, views: &ViewSections) {
    r.section(t(tr_mark!("cmd.office")));
    let prefs = PREFS.get(views);
    choice_of::<HolidayRegion>(
        r,
        t("office.holidays"),
        t("office.holidays_help"),
        prefs.hours.region(),
        |s, region| _ = PREFS.change(s, |p| p.hours.set_region(region)),
    );
    choice_of::<WeekStart>(r, t("office.week_start"), "", prefs.hours.week_start(), |s, start| {
        _ = PREFS.change(s, |p| p.hours.set_week_start(start));
    });
    r.toggle(
        t("office.show_free_days"),
        t("office.show_free_days_help"),
        prefs.free_days == FreeDays::Shown,
        Box::new(|s, shown| {
            let free_days = if shown { FreeDays::Shown } else { FreeDays::Folded };
            _ = PREFS.change(s, |p| p.free_days = free_days);
        }),
    );
    r.toggle(
        t("office.sounds"),
        t("office.sounds_help"),
        prefs.sounds == Sounds::On,
        Box::new(|s, on| _ = PREFS.change(s, |p| p.sounds = if on { Sounds::On } else { Sounds::Off })),
    );
    choice_of::<SearchInterval>(
        r,
        t("office.search_interval"),
        t("office.search_interval_help"),
        prefs.search_interval,
        |s, interval| _ = PREFS.change(s, |p| p.search_interval = interval),
    );
    r.help(t("office.work_days_help"));
    for weekday in WorkingHours::WEEK {
        r.toggle(
            weekday_name(weekday),
            "",
            prefs.hours.is_work_weekday(weekday),
            Box::new(move |s, works| {
                let day = if works { WorkDay::usual() } else { WorkDay::Free };
                _ = PREFS.change(s, |p| p.hours.set_weekday(weekday, day));
            }),
        );
    }
}
