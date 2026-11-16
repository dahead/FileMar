//! How dates and times are shown (list columns, Properties, tooltips, batch rename): a preset (ISO, the UI
//! language's short or long format, relative) or a custom chrono/strftime pattern, seconds on or off. The chosen
//! format is compiled once ([`DateFormat::new`]) and kept process-wide ([`set_format`], like the UI language), so
//! formatting a row only writes into the caller's buffer.

use crate::i18n::{Language, t};
use crate::tr_mark;
use chrono::format::{Fixed, Item, StrftimeItems};
use chrono::{DateTime, Datelike, Local, NaiveDate, TimeDelta, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::sync::{Arc, RwLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateStyle {
    /// "2026-11-06 14:33"
    #[default]
    Iso,
    /// The UI language's short format: "11/6/2026 2:33 PM", "06.11.2026 14:33".
    Short,
    /// The UI language's long format: "November 6, 2026 2:33 PM", "6. November 2026 14:33".
    Long,
    /// "Just now", "5 min ago", "Today 14:33", "Yesterday 14:33", else the short format.
    Relative,
    /// The user's chrono/strftime pattern ([`DateSettings::pattern`]).
    Custom,
}

impl DateStyle {
    pub const ALL: [DateStyle; 5] =
        [DateStyle::Iso, DateStyle::Short, DateStyle::Long, DateStyle::Relative, DateStyle::Custom];

    /// The name shown in the settings (message id, translated with `t`).
    pub fn label(self) -> &'static str {
        match self {
            DateStyle::Iso => tr_mark!("date.style_iso"),
            DateStyle::Short => tr_mark!("date.style_short"),
            DateStyle::Long => tr_mark!("date.style_long"),
            DateStyle::Relative => tr_mark!("date.style_relative"),
            DateStyle::Custom => tr_mark!("date.custom_pattern"),
        }
    }
}

/// The date settings as stored in `settings.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DateSettings {
    pub style: DateStyle,
    /// chrono/strftime pattern for [`DateStyle::Custom`] ("%d.%m.%Y %H:%M").
    pub pattern: String,
    pub seconds: bool,
}

/// The example shown in an empty pattern field.
pub const PATTERN_EXAMPLE: &str = "%Y-%m-%d %H:%M";

/// Whether `pattern` is a valid, non-empty chrono/strftime pattern.
pub fn pattern_valid(pattern: &str) -> bool {
    !pattern.trim().is_empty() && StrftimeItems::new(pattern).all(|i| !matches!(i, Item::Error))
}

// The language's formats are strftime patterns in the translation catalogs.
// TRANSLATORS: strftime pattern of a short date: %d day, %m month, %Y year, %-d / %-m without a leading zero.
const SHORT_DATE: &str = tr_mark!("date.pattern_short");
// TRANSLATORS: strftime pattern of a long date: %B is the month's name (translated with the month names).
const LONG_DATE: &str = tr_mark!("date.pattern_long");
// TRANSLATORS: strftime pattern of a time: %H hour 00-23, %I hour 01-12, %M minute, %p AM/PM, %-H without zero.
const TIME: &str = tr_mark!("date.pattern_time");
// TRANSLATORS: the time pattern with seconds (%S).
const TIME_SECONDS: &str = tr_mark!("date.pattern_time_seconds");
const MONTHS: [&str; 12] = [
    tr_mark!("date.january"),
    tr_mark!("date.february"),
    tr_mark!("date.march"),
    tr_mark!("date.april"),
    tr_mark!("date.may"),
    tr_mark!("date.june"),
    tr_mark!("date.july"),
    tr_mark!("date.august"),
    tr_mark!("date.september"),
    tr_mark!("date.october"),
    tr_mark!("date.november"),
    tr_mark!("date.december"),
];

/// A compiled date format.
#[derive(Clone, Debug)]
pub struct DateFormat {
    style: DateStyle,
    seconds: bool,
    /// The language's short and long date and its time (with seconds when they are on).
    short: Vec<Item<'static>>,
    long: Vec<Item<'static>>,
    time: Vec<Item<'static>>,
    /// The month names of the language (`%B`).
    months: [&'static str; 12],
    /// The custom pattern's items (empty for the presets or an invalid pattern, which falls back to ISO).
    custom: Vec<Item<'static>>,
}

impl Default for DateFormat {
    fn default() -> Self {
        Self::new(&DateSettings::default(), Language::ENGLISH)
    }
}

/// The items of `pattern`; empty when it is not valid.
fn items(pattern: &str) -> Vec<Item<'static>> {
    pattern_valid(pattern).then(|| StrftimeItems::new(pattern).parse_to_owned().ok()).flatten().unwrap_or_default()
}

/// The items of the pattern `id` in the language, or in English when the language's pattern is not valid.
fn language_items(lang: Language, id: &'static str) -> Vec<Item<'static>> {
    let translated = items(lang.text(id));
    if translated.is_empty() { items(Language::ENGLISH.text(id)) } else { translated }
}

impl DateFormat {
    pub fn new(settings: &DateSettings, lang: Language) -> Self {
        let mut style = settings.style;
        let mut custom = Vec::new();
        if style == DateStyle::Custom {
            custom = items(&settings.pattern);
            if custom.is_empty() {
                style = DateStyle::Iso;
            }
        }
        Self {
            style,
            seconds: settings.seconds,
            short: language_items(lang, SHORT_DATE),
            long: language_items(lang, LONG_DATE),
            time: language_items(lang, if settings.seconds { TIME_SECONDS } else { TIME }),
            months: MONTHS.map(|m| lang.text(m)),
            custom,
        }
    }

    /// `items` for `at`, with the language's month names for `%B`.
    fn write_items(&self, at: &DateTime<Local>, items: &[Item<'static>], out: &mut String) {
        let mut rest = items;
        while let Some(k) = rest.iter().position(|i| matches!(i, Item::Fixed(Fixed::LongMonthName))) {
            let _ = write!(out, "{}", at.format_with_items(rest[..k].iter()));
            out.push_str(self.months[at.month0() as usize % 12]);
            rest = &rest[k + 1..];
        }
        let _ = write!(out, "{}", at.format_with_items(rest.iter()));
    }

    /// Date and time of `unix` (seconds) into `out` (cleared first); empty for 0 (unknown). `now` is the current
    /// Unix time (relative dates; pass the same value for all rows of a frame).
    pub fn write(&self, unix: i64, now: i64, out: &mut String) {
        out.clear();
        let Some(at) = local(unix) else { return };
        match self.style {
            DateStyle::Iso => self.iso(&at, out),
            DateStyle::Short => self.short(&at, out),
            DateStyle::Long => self.long(&at, out),
            DateStyle::Custom => self.write_items(&at, &self.custom, out),
            DateStyle::Relative => self.relative(&at, unix, now, out),
        }
    }

    /// The date alone (no time), for file names: "2026-11-06", "06.11.2026", "6. November 2026". Relative dates
    /// use the short form; custom patterns are used as they are. Characters not allowed in file names on any
    /// platform (`/ \ :`) become `-`.
    pub fn write_date(&self, unix: i64, out: &mut String) {
        out.clear();
        let Some(at) = local(unix) else { return };
        match self.style {
            DateStyle::Iso => {
                let _ = write!(out, "{:04}-{:02}-{:02}", at.year(), at.month(), at.day());
            }
            DateStyle::Short | DateStyle::Relative => self.write_items(&at, &self.short, out),
            DateStyle::Long => self.write_items(&at, &self.long, out),
            DateStyle::Custom => self.write_items(&at, &self.custom, out),
        }
        if out.contains(['/', '\\', ':']) {
            *out = out.replace(['/', '\\', ':'], "-");
        }
    }

    fn iso(&self, at: &DateTime<Local>, out: &mut String) {
        let _ = write!(out, "{:04}-{:02}-{:02} ", at.year(), at.month(), at.day());
        self.time_24(at, out);
    }

    fn short(&self, at: &DateTime<Local>, out: &mut String) {
        self.write_items(at, &self.short, out);
        out.push(' ');
        self.write_items(at, &self.time, out);
    }

    fn long(&self, at: &DateTime<Local>, out: &mut String) {
        self.write_items(at, &self.long, out);
        out.push(' ');
        self.write_items(at, &self.time, out);
    }

    fn time_24(&self, at: &DateTime<Local>, out: &mut String) {
        let _ = write!(out, "{:02}:{:02}", at.hour(), at.minute());
        if self.seconds {
            let _ = write!(out, ":{:02}", at.second());
        }
    }

    fn relative(&self, at: &DateTime<Local>, unix: i64, now: i64, out: &mut String) {
        let ago = now - unix;
        if (0..60).contains(&ago) {
            out.push_str(t("date.just_now"));
            return;
        }
        if (60..3600).contains(&ago) {
            // The translated template filled in place (no allocation per row).
            let (before, after) = t("date.min_ago").split_once("{}").unwrap_or(("", " min ago"));
            let _ = write!(out, "{before}{}{after}", ago / 60);
            return;
        }
        let today = local(now).map(|n| n.date_naive());
        let day = at.date_naive();
        if today == Some(day) {
            out.push_str(t("common.today"));
        } else if today.and_then(|d| d.pred_opt()) == Some(day) {
            out.push_str(t("common.yesterday"));
        } else {
            return self.short(at, out);
        }
        out.push(' ');
        self.write_items(at, &self.time, out);
    }
}

fn local(unix: i64) -> Option<DateTime<Local>> {
    if unix == 0 { None } else { Local.timestamp_opt(unix, 0).single() }
}

static CURRENT: RwLock<Option<Arc<DateFormat>>> = RwLock::new(None);

/// Makes `format` the process-wide date format (settings loaded or changed, language changed).
pub fn set_format(format: DateFormat) {
    if let Ok(mut current) = CURRENT.write() {
        *current = Some(Arc::new(format));
    }
}

/// The process-wide date format (ISO until [`set_format`] runs).
pub fn current() -> Arc<DateFormat> {
    CURRENT.read().ok().and_then(|c| c.clone()).unwrap_or_default()
}

/// Start of `day` in `tz` (Unix seconds): local midnight, or where the clocks jump forward at 00:00 (Chile,
/// Paraguay, Cuba, Lebanon, Egypt) and midnight does not exist, the first valid local time after it.
pub fn day_start<Tz: TimeZone>(tz: &Tz, day: NaiveDate) -> Option<i64> {
    let midnight = day.and_hms_opt(0, 0, 0)?;
    // Offsets and their changes are whole quarter hours; a gap never spans a whole day.
    (0..24 * 4)
        .find_map(|q| tz.from_local_datetime(&(midnight + TimeDelta::minutes(15 * q))).earliest())
        .map(|t| t.timestamp())
}

/// [`day_start`] in the local time zone.
pub fn local_day_start(day: NaiveDate) -> Option<i64> {
    day_start(&Local, day)
}

/// The current Unix time in seconds.
pub fn now() -> i64 {
    Local::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, LocalResult, NaiveDateTime};

    /// UTC-4 until the clocks go from 00:00 to 01:00 on 2026-09-06, then UTC-3 (like Chile).
    #[derive(Clone)]
    struct GapAtMidnight;

    const GAP_DAY: (i32, u32, u32) = (2026, 9, 6);

    fn gap_day() -> NaiveDate {
        NaiveDate::from_ymd_opt(GAP_DAY.0, GAP_DAY.1, GAP_DAY.2).unwrap()
    }

    fn west(hours: i32) -> FixedOffset {
        FixedOffset::west_opt(hours * 3600).unwrap()
    }

    impl TimeZone for GapAtMidnight {
        type Offset = FixedOffset;
        fn from_offset(_: &FixedOffset) -> Self {
            GapAtMidnight
        }
        fn offset_from_local_date(&self, _: &NaiveDate) -> LocalResult<FixedOffset> {
            LocalResult::Single(west(3))
        }
        fn offset_from_local_datetime(&self, t: &NaiveDateTime) -> LocalResult<FixedOffset> {
            if t.date() == gap_day() && t.hour() == 0 {
                return LocalResult::None;
            }
            LocalResult::Single(if t.date() < gap_day() { west(4) } else { west(3) })
        }
        fn offset_from_utc_date(&self, _: &NaiveDate) -> FixedOffset {
            west(3)
        }
        fn offset_from_utc_datetime(&self, _: &NaiveDateTime) -> FixedOffset {
            west(3)
        }
    }

    #[test]
    fn a_day_without_midnight_starts_at_its_first_valid_time() {
        let one_am = DateTime::parse_from_rfc3339("2026-09-06T01:00:00-03:00").unwrap().timestamp();
        assert_eq!(day_start(&GapAtMidnight, gap_day()), Some(one_am));
        let before = DateTime::parse_from_rfc3339("2026-09-05T00:00:00-04:00").unwrap().timestamp();
        assert_eq!(day_start(&GapAtMidnight, gap_day().pred_opt().unwrap()), Some(before));
    }

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> i64 {
        Local.with_ymd_and_hms(y, mo, d, h, mi, s).single().map(|t| t.timestamp()).unwrap_or_default()
    }

    fn fmt(style: DateStyle, seconds: bool, german: bool) -> DateFormat {
        let lang = if german { Language::from_code("de") } else { Language::ENGLISH };
        DateFormat::new(&DateSettings { style, pattern: String::new(), seconds }, lang)
    }

    fn show(f: &DateFormat, unix: i64, now: i64) -> String {
        let mut out = String::from("old");
        f.write(unix, now, &mut out);
        out
    }

    #[test]
    fn presets_follow_the_language() {
        let t = at(2026, 11, 6, 14, 33, 7);
        assert_eq!(show(&fmt(DateStyle::Iso, false, false), t, t), "2026-11-06 14:33");
        assert_eq!(show(&fmt(DateStyle::Iso, true, false), t, t), "2026-11-06 14:33:07");
        assert_eq!(show(&fmt(DateStyle::Short, false, false), t, t), "11/6/2026 2:33 PM");
        assert_eq!(show(&fmt(DateStyle::Short, false, true), t, t), "06.11.2026 14:33");
        assert_eq!(show(&fmt(DateStyle::Long, true, false), t, t), "November 6, 2026 2:33:07 PM");
        assert_eq!(show(&fmt(DateStyle::Long, false, true), t, t), "6. November 2026 14:33");
    }

    #[test]
    fn unknown_time_is_empty() {
        assert_eq!(show(&fmt(DateStyle::Long, false, false), 0, 0), "");
    }

    #[test]
    fn relative_dates() {
        let now = at(2026, 11, 6, 14, 33, 0);
        let f = fmt(DateStyle::Relative, false, true);
        assert_eq!(show(&f, now - 5 * 60, now), crate::tf!("date.min_ago", 5));
        assert_eq!(show(&f, at(2026, 11, 6, 9, 5, 0), now), format!("{} 09:05", t("common.today")));
        assert_eq!(show(&f, at(2026, 11, 5, 9, 5, 0), now), format!("{} 09:05", t("common.yesterday")));
        assert_eq!(show(&f, at(2026, 10, 1, 9, 5, 0), now), "01.10.2026 09:05");
    }

    #[test]
    fn custom_pattern_and_fallback() {
        let t = at(2026, 11, 6, 14, 33, 0);
        let custom = |pattern: &str| {
            let s = DateSettings { style: DateStyle::Custom, pattern: pattern.into(), seconds: false };
            show(&DateFormat::new(&s, Language::ENGLISH), t, t)
        };
        assert_eq!(custom("%d.%m.%y"), "06.11.26");
        assert_eq!(custom("%Q"), "2026-11-06 14:33");
        assert!(!pattern_valid(" "));
    }

    #[test]
    fn file_name_dates_have_no_separators_that_files_cannot_hold() {
        let t = at(2026, 11, 6, 14, 33, 0);
        let mut out = String::new();
        fmt(DateStyle::Short, false, false).write_date(t, &mut out);
        assert_eq!(out, "11-6-2026");
    }
}
