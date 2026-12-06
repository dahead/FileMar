//! How dates and times are shown (list columns, Properties, tooltips, batch rename): a preset (ISO, the UI
//! language's short or long format, relative) or a custom chrono/strftime pattern, seconds on or off. The chosen
//! format is compiled once ([`DateFormat::new`]), so formatting a row only writes into the caller's buffer. The
//! format in effect is kept by the presentation layer (ui-base's `format`), next to the UI language.

use crate::time::Timestamp;
use chrono::format::{Fixed, Item, StrftimeItems};
use chrono::{DateTime, Datelike, Local, NaiveDate, TimeDelta, TimeZone, Timelike};
use filemar_i18n::tr_mark;
use filemar_i18n::{Language, t};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

/// How dates are shown: a preset or the user's own pattern.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
    /// The user's pattern.
    Custom(DatePattern),
}

impl DateStyle {
    pub fn kind(&self) -> DateStyleKind {
        match self {
            DateStyle::Iso => DateStyleKind::Iso,
            DateStyle::Short => DateStyleKind::Short,
            DateStyle::Long => DateStyleKind::Long,
            DateStyle::Relative => DateStyleKind::Relative,
            DateStyle::Custom(_) => DateStyleKind::Custom,
        }
    }
}

/// The kinds of [`DateStyle`] the settings offer; stored by these names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateStyleKind {
    #[default]
    Iso,
    Short,
    Long,
    Relative,
    Custom,
}

impl DateStyleKind {
    pub const ALL: [DateStyleKind; 5] =
        [DateStyleKind::Iso, DateStyleKind::Short, DateStyleKind::Long, DateStyleKind::Relative, DateStyleKind::Custom];

    /// The name shown in the settings (message id, translated with `t`).
    pub fn label(self) -> &'static str {
        match self {
            DateStyleKind::Iso => tr_mark!("date.style_iso"),
            DateStyleKind::Short => tr_mark!("date.style_short"),
            DateStyleKind::Long => tr_mark!("date.style_long"),
            DateStyleKind::Relative => tr_mark!("date.style_relative"),
            DateStyleKind::Custom => tr_mark!("date.custom_pattern"),
        }
    }
}

/// A valid, non-empty chrono/strftime pattern ("%d.%m.%Y %H:%M"), checked where it is typed or read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatePattern(String);

impl DatePattern {
    /// `text` as a pattern; `None` when it is empty or not a valid pattern.
    pub fn new(text: &str) -> Option<DatePattern> {
        let valid = !text.trim().is_empty() && StrftimeItems::new(text).all(|i| !matches!(i, Item::Error));
        valid.then(|| DatePattern(text.to_owned()))
    }

    /// The pattern a custom style starts with ([`PATTERN_EXAMPLE`]).
    pub fn example() -> DatePattern {
        DatePattern(PATTERN_EXAMPLE.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn items(&self) -> Vec<Item<'static>> {
        StrftimeItems::new(&self.0).parse_to_owned().unwrap_or_default()
    }
}

/// The date settings. Stored as `style` (the kind's name), `pattern` (the custom pattern, also while a preset is
/// chosen; `""` for none) and `seconds`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredDates", into = "StoredDates")]
pub struct DateSettings {
    style: DateStyle,
    /// The custom pattern last used while a preset is chosen (chosen again with the custom style).
    kept_pattern: Option<DatePattern>,
    pub seconds: bool,
}

impl DateSettings {
    pub fn style(&self) -> &DateStyle {
        &self.style
    }

    /// The custom pattern: the one in use, else the one kept while a preset is chosen.
    pub fn pattern(&self) -> Option<&DatePattern> {
        match &self.style {
            DateStyle::Custom(pattern) => Some(pattern),
            _ => self.kept_pattern.as_ref(),
        }
    }

    /// Chooses the style of `kind`: the custom style with the kept pattern (else the example); a preset keeps the
    /// custom pattern for later.
    pub fn choose(&mut self, kind: DateStyleKind) {
        if kind == self.style.kind() {
            return;
        }
        let pattern = self.pattern().cloned();
        self.style = match kind {
            DateStyleKind::Iso => DateStyle::Iso,
            DateStyleKind::Short => DateStyle::Short,
            DateStyleKind::Long => DateStyle::Long,
            DateStyleKind::Relative => DateStyle::Relative,
            DateStyleKind::Custom => DateStyle::Custom(pattern.clone().unwrap_or_else(DatePattern::example)),
        };
        self.kept_pattern = if kind == DateStyleKind::Custom { None } else { pattern };
    }

    /// Uses the custom style with `pattern`.
    pub fn set_pattern(&mut self, pattern: DatePattern) {
        self.style = DateStyle::Custom(pattern);
        self.kept_pattern = None;
    }
}

/// [`DateSettings`] as `settings.toml` holds them; a custom style without a valid pattern reads as ISO, which is what
/// it showed.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredDates {
    style: DateStyleKind,
    pattern: String,
    seconds: bool,
}

impl From<StoredDates> for DateSettings {
    fn from(stored: StoredDates) -> DateSettings {
        let pattern = DatePattern::new(&stored.pattern);
        let style = match (stored.style, pattern.clone()) {
            (DateStyleKind::Iso, _) | (DateStyleKind::Custom, None) => DateStyle::Iso,
            (DateStyleKind::Short, _) => DateStyle::Short,
            (DateStyleKind::Long, _) => DateStyle::Long,
            (DateStyleKind::Relative, _) => DateStyle::Relative,
            (DateStyleKind::Custom, Some(pattern)) => DateStyle::Custom(pattern),
        };
        let kept_pattern = if matches!(style, DateStyle::Custom(_)) { None } else { pattern };
        DateSettings { style, kept_pattern, seconds: stored.seconds }
    }
}

impl From<DateSettings> for StoredDates {
    fn from(dates: DateSettings) -> StoredDates {
        let pattern = dates.pattern().map_or_else(String::new, |p| p.as_str().to_owned());
        StoredDates { style: dates.style.kind(), pattern, seconds: dates.seconds }
    }
}

/// The example shown in an empty pattern field.
pub const PATTERN_EXAMPLE: &str = "%Y-%m-%d %H:%M";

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
    style: DateStyleKind,
    seconds: bool,
    /// The language's short and long date and its time (with seconds when they are on).
    short: Vec<Item<'static>>,
    long: Vec<Item<'static>>,
    time: Vec<Item<'static>>,
    /// The month names of the language (`%B`).
    months: [&'static str; 12],
    /// The custom pattern's items (empty for the presets).
    custom: Vec<Item<'static>>,
}

impl Default for DateFormat {
    fn default() -> Self {
        Self::new(&DateSettings::default(), Language::ENGLISH)
    }
}

/// The items of the pattern `id` in the language, or in English when the language's pattern is not valid.
fn language_items(lang: Language, id: &'static str) -> Vec<Item<'static>> {
    DatePattern::new(lang.text(id))
        .or_else(|| DatePattern::new(Language::ENGLISH.text(id)))
        .map_or_else(Vec::new, |p| p.items())
}

impl DateFormat {
    pub fn new(settings: &DateSettings, lang: Language) -> Self {
        let custom = match &settings.style {
            DateStyle::Custom(pattern) => pattern.items(),
            _ => Vec::new(),
        };
        Self {
            style: settings.style.kind(),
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

    /// Date and time of `time` into `out` (cleared first); empty for an unknown time. `now` is the current time
    /// (relative dates; pass the same value for all rows of a frame).
    pub fn write(&self, time: Option<Timestamp>, now: Timestamp, out: &mut String) {
        out.clear();
        let Some(time) = time else { return };
        let Some(at) = time.local() else { return };
        match self.style {
            DateStyleKind::Iso => self.iso(&at, out),
            DateStyleKind::Short => self.short(&at, out),
            DateStyleKind::Long => self.long(&at, out),
            DateStyleKind::Custom => self.write_items(&at, &self.custom, out),
            DateStyleKind::Relative => self.relative(&at, time, now, out),
        }
    }

    /// The name of month `m0` (0 = January) in the language.
    pub fn month_name(&self, m0: usize) -> &'static str {
        self.months[m0 % 12]
    }

    /// The date alone (no time), for file names: "2026-11-06", "06.11.2026", "6. November 2026". Relative dates
    /// use the short form; custom patterns are used as they are. Characters not allowed in file names on any
    /// platform (`/ \ :`) become `-`.
    pub fn write_date(&self, time: Option<Timestamp>, out: &mut String) {
        out.clear();
        let Some(at) = time.and_then(Timestamp::local) else { return };
        match self.style {
            DateStyleKind::Iso => {
                let _ = write!(out, "{:04}-{:02}-{:02}", at.year(), at.month(), at.day());
            }
            DateStyleKind::Short | DateStyleKind::Relative => self.write_items(&at, &self.short, out),
            DateStyleKind::Long => self.write_items(&at, &self.long, out),
            DateStyleKind::Custom => self.write_items(&at, &self.custom, out),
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

    fn relative(&self, at: &DateTime<Local>, time: Timestamp, now: Timestamp, out: &mut String) {
        let ago = now.since(time).map(|d| d.as_secs());
        if ago.is_some_and(|s| s < 60) {
            out.push_str(t("date.just_now"));
            return;
        }
        if let Some(ago @ 60..3600) = ago {
            // The translated template filled in place (no allocation per row).
            let (before, after) = t("date.min_ago").split_once("{}").unwrap_or(("", " min ago"));
            let _ = write!(out, "{before}{}{after}", ago / 60);
            return;
        }
        let today = now.local().map(|n| n.date_naive());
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

/// Start of `day` in `tz`: local midnight, or where the clocks jump forward at 00:00 (Chile,
/// Paraguay, Cuba, Lebanon, Egypt) and midnight does not exist, the first valid local time after it.
pub fn day_start<Tz: TimeZone>(tz: &Tz, day: NaiveDate) -> Option<Timestamp> {
    let midnight = day.and_hms_opt(0, 0, 0)?;
    // Offsets and their changes are whole quarter hours; a gap never spans a whole day.
    (0..24 * 4)
        .find_map(|q| tz.from_local_datetime(&(midnight + TimeDelta::minutes(15 * q))).earliest())
        .and_then(|t| Timestamp::from_unix(t.timestamp()))
}

/// [`day_start`] in the local time zone.
pub fn local_day_start(day: NaiveDate) -> Option<Timestamp> {
    day_start(&Local, day)
}
