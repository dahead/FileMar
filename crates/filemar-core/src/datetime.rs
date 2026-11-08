//! How dates and times are shown (list columns, Properties, tooltips, batch rename): a preset (ISO, the UI
//! language's short or long format, relative) or a custom chrono/strftime pattern, seconds on or off. The chosen
//! format is compiled once ([`DateFormat::new`]) and kept process-wide ([`set_format`], like the UI language), so
//! formatting a row only writes into the caller's buffer.

use crate::i18n::{Language, t};
use chrono::format::{Item, StrftimeItems};
use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};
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

    /// The name shown in the settings (US English key).
    pub fn label(self) -> &'static str {
        match self {
            DateStyle::Iso => "ISO (2026-11-06 14:33)",
            DateStyle::Short => "Short (language format)",
            DateStyle::Long => "Long (language format)",
            DateStyle::Relative => "Relative (5 min ago, Yesterday)",
            DateStyle::Custom => "Custom pattern",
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

/// A compiled date format.
#[derive(Clone, Debug)]
pub struct DateFormat {
    style: DateStyle,
    seconds: bool,
    german: bool,
    /// The custom pattern's items (empty for the presets or an invalid pattern, which falls back to ISO).
    custom: Vec<Item<'static>>,
}

impl Default for DateFormat {
    fn default() -> Self {
        Self { style: DateStyle::Iso, seconds: false, german: false, custom: Vec::new() }
    }
}

impl DateFormat {
    pub fn new(settings: &DateSettings, lang: Language) -> Self {
        let mut style = settings.style;
        let mut custom = Vec::new();
        if style == DateStyle::Custom {
            match pattern_valid(&settings.pattern).then(|| StrftimeItems::new(&settings.pattern).parse_to_owned()) {
                Some(Ok(items)) => custom = items,
                _ => style = DateStyle::Iso,
            }
        }
        Self { style, seconds: settings.seconds, german: lang == Language::German, custom }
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
            DateStyle::Custom => {
                let _ = write!(out, "{}", at.format_with_items(self.custom.iter()));
            }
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
            DateStyle::Short | DateStyle::Relative => self.short_date(&at, out),
            DateStyle::Long => self.long_date(&at, out),
            DateStyle::Custom => {
                let _ = write!(out, "{}", at.format_with_items(self.custom.iter()));
            }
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
        self.short_date(at, out);
        out.push(' ');
        self.time(at, out);
    }

    fn long(&self, at: &DateTime<Local>, out: &mut String) {
        self.long_date(at, out);
        out.push(' ');
        self.time(at, out);
    }

    fn short_date(&self, at: &DateTime<Local>, out: &mut String) {
        let _ = if self.german {
            write!(out, "{:02}.{:02}.{:04}", at.day(), at.month(), at.year())
        } else {
            write!(out, "{}/{}/{:04}", at.month(), at.day(), at.year())
        };
    }

    fn long_date(&self, at: &DateTime<Local>, out: &mut String) {
        let month = month_name(at.month0() as usize, self.german);
        let _ = if self.german {
            write!(out, "{}. {month} {:04}", at.day(), at.year())
        } else {
            write!(out, "{month} {}, {:04}", at.day(), at.year())
        };
    }

    /// The language's time: 24 hours in German, "2:33 PM" in English.
    fn time(&self, at: &DateTime<Local>, out: &mut String) {
        if self.german {
            return self.time_24(at, out);
        }
        let (pm, hour) = at.hour12();
        let _ = write!(out, "{hour}:{:02}", at.minute());
        if self.seconds {
            let _ = write!(out, ":{:02}", at.second());
        }
        out.push_str(if pm { " PM" } else { " AM" });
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
            out.push_str(t("Just now"));
            return;
        }
        if (60..3600).contains(&ago) {
            // The translated template filled in place (no allocation per row).
            let (before, after) = t("{} min ago").split_once("{}").unwrap_or(("", " min ago"));
            let _ = write!(out, "{before}{}{after}", ago / 60);
            return;
        }
        let today = local(now).map(|n| n.date_naive());
        let day = at.date_naive();
        if today == Some(day) {
            out.push_str(t("Today"));
        } else if today.and_then(|d| d.pred_opt()) == Some(day) {
            out.push_str(t("Yesterday"));
        } else {
            return self.short(at, out);
        }
        out.push(' ');
        self.time(at, out);
    }
}

fn local(unix: i64) -> Option<DateTime<Local>> {
    if unix == 0 { None } else { Local.timestamp_opt(unix, 0).single() }
}

fn month_name(month0: usize, german: bool) -> &'static str {
    const EN: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const DE: [&str; 12] = [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ];
    let names = if german { &DE } else { &EN };
    names[month0.min(11)]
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

/// The current Unix time in seconds.
pub fn now() -> i64 {
    Local::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> i64 {
        Local.with_ymd_and_hms(y, mo, d, h, mi, s).single().map(|t| t.timestamp()).unwrap_or_default()
    }

    fn fmt(style: DateStyle, seconds: bool, german: bool) -> DateFormat {
        let lang = if german { Language::German } else { Language::English };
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
    }

    #[test]
    fn unknown_time_is_empty() {
        assert_eq!(show(&fmt(DateStyle::Long, false, false), 0, 0), "");
    }

    #[test]
    fn relative_dates() {
        let now = at(2026, 11, 6, 14, 33, 0);
        let f = fmt(DateStyle::Relative, false, true);
        assert_eq!(show(&f, now - 5 * 60, now), crate::tf!("{} min ago", 5));
        assert_eq!(show(&f, at(2026, 11, 6, 9, 5, 0), now), format!("{} 09:05", t("Today")));
        assert_eq!(show(&f, at(2026, 11, 5, 9, 5, 0), now), format!("{} 09:05", t("Yesterday")));
        assert_eq!(show(&f, at(2026, 10, 1, 9, 5, 0), now), "01.10.2026 09:05");
    }

    #[test]
    fn custom_pattern_and_fallback() {
        let t = at(2026, 11, 6, 14, 33, 0);
        let custom = |pattern: &str| {
            let s = DateSettings { style: DateStyle::Custom, pattern: pattern.into(), seconds: false };
            show(&DateFormat::new(&s, Language::English), t, t)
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
