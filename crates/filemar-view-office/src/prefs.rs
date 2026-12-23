//! What the user set up for the office ([`OfficePrefs`]): its section of the settings with the working hours, the
//! timer's times, the season outside, the sounds, the reminder to drink, the search for suggestions and where things stand on the desk, and its rows on the settings page.

use crate::SPEC;
use crate::dates::weekday_name;
use crate::model::{
    Arrangement, ClockTime, DrinkReminder, HolidayRegion, Lookback, OnDesk, Rhythm, Rounds, SearchInterval,
    SearchPlaces, SeasonChoice, Stretch, TimerLength, WeekStart, WorkDay, WorkEnd, WorkingHours,
};
use crate::wording::stretch_name;
use chrono::Weekday;
use filemar_audio::sound::Sound;
use filemar_core::view_sections::{Section, ViewSections};
use filemar_fs::path::LocalPath;
use filemar_i18n::{t, tf, tn, tr_mark};
use filemar_view::settings_rows::{
    ChoiceOption, FolderFacts, ListedFolder, SettingsRows, SettingsSpec, choice_of, options_of,
};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

pub(crate) const PREFS: Section<OfficePrefs> = Section::new(SPEC.id);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct OfficePrefs {
    /// What the user works on, in the whole office.
    pub(crate) on_desk: OnDesk,
    pub(crate) hours: WorkingHours,
    /// The timer's times.
    pub(crate) rhythm: Rhythm,
    /// The season outside the window.
    pub(crate) season: SeasonChoice,
    pub(crate) sounds: Sounds,
    pub(crate) drinking: DrinkReminder,
    /// Where and how often filemar looks for what it could suggest.
    #[serde(skip_serializing_if = "SearchPlaces::are_usual")]
    pub(crate) search_places: SearchPlaces,
    pub(crate) search_interval: SearchInterval,
    /// How long ago a change may be for something to be suggested.
    pub(crate) lookback: Lookback,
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
    choice_of::<SeasonChoice>(r, t("office.season"), t("office.season_help"), prefs.season, |s, season| {
        _ = PREFS.change(s, |p| p.season = season);
    });
    r.toggle(
        t("office.sounds"),
        t("office.sounds_help"),
        prefs.sounds == Sounds::On,
        Box::new(|s, on| _ = PREFS.change(s, |p| p.sounds = if on { Sounds::On } else { Sounds::Off })),
    );
    choice_of::<DrinkReminder>(r, t("office.drinking"), "", prefs.drinking, |s, drinking| {
        _ = PREFS.change(s, |p| p.drinking = drinking);
    });
    timer_rows(r, prefs.rhythm);
    choice_of::<SearchInterval>(
        r,
        t("office.search_interval"),
        t("office.search_interval_help"),
        prefs.search_interval,
        |s, interval| _ = PREFS.change(s, |p| p.search_interval = interval),
    );
    let spans = Lookback::ALL.map(|lookback| (lookback, tn!("office.days", lookback.days()).into()));
    let spans = options_of(prefs.lookback, spans, |s, lookback| _ = PREFS.change(s, |p| p.lookback = lookback));
    r.slider(t("office.lookback"), t("office.lookback_help"), spans);
    search_places(r, &prefs.search_places);
    r.help(t("office.work_days_help"));
    for weekday in prefs.hours.week_of_weekdays() {
        r.choices(weekday_name(weekday), "", working_time(weekday, &prefs.hours));
    }
}

/// How long the timer runs for work and breaks, and after how many rounds the long break comes.
fn timer_rows(r: &mut dyn SettingsRows, rhythm: Rhythm) {
    for stretch in Stretch::ALL {
        let lengths = TimerLength::all().map(|length| (length, tf!("office.minutes", length.minutes()).into()));
        let options = options_of(rhythm.length(stretch), lengths, move |s, length| {
            _ = PREFS.change(s, |p| p.rhythm.set_length(stretch, length));
        });
        r.choice(&tf!("office.timer_length", stretch_name(stretch)), "", options);
    }
    let rounds = Rounds::all().map(|rounds| (rounds, rounds.count().to_string().into()));
    let options = options_of(rhythm.rounds, rounds, |s, rounds| _ = PREFS.change(s, |p| p.rhythm.rounds = rounds));
    r.choice(t("office.rounds"), t("office.rounds_help"), options);
}

/// The folders filemar looks through for what it could suggest.
fn search_places(r: &mut dyn SettingsRows, places: &SearchPlaces) {
    let FolderFacts { home, case } = r.folder_facts();
    let listed = |path: LocalPath| {
        let (folder, home) = (path.clone(), home.clone());
        let remove = move |s: &mut ViewSections| {
            _ = PREFS.change(s, |p| p.search_places.remove(&folder, home.as_ref(), case));
        };
        ListedFolder { path, remove: Rc::new(remove) }
    };
    let folders = places.folders(home.as_ref()).into_iter().map(listed).collect();
    let add = move |s: &mut ViewSections, folder: LocalPath| {
        _ = PREFS.change(s, |p| p.search_places.add(folder.clone(), home.as_ref(), case));
    };
    r.folders(t("office.search_places"), t("office.search_places_help"), folders, Rc::new(add));
}

/// The drop-downs for a weekday: whether the user works on it, and from when to when.
fn working_time(weekday: Weekday, hours: &WorkingHours) -> Vec<Vec<ChoiceOption>> {
    let works = [(true, t("office.works").into()), (false, t("office.free").into())];
    let works = options_of(hours.is_work_weekday(weekday), works, move |s, works| {
        _ = PREFS.change(s, |p| p.hours.set_works(weekday, works));
    });
    let times = |end: WorkEnd| {
        let WorkDay::Working(slot) = hours.weekday(weekday) else { return None };
        let times = hours.ends_to_choose(weekday, end).into_iter();
        let times = times.map(|minutes| (minutes, ClockTime::end_text(minutes).into()));
        Some(options_of(end.minutes(slot), times, move |s, minutes| {
            _ = PREFS.change(s, |p| p.hours.move_end(weekday, end, minutes));
        }))
    };
    let (start, stop) = (times(WorkEnd::Start), times(WorkEnd::Stop));
    std::iter::once(works).chain(start).chain(stop).collect()
}
