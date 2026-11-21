//! The timeline's "Go to date" field: what the user typed as a local period. A year ("2024"), a month ("2024-03",
//! "03.2024", "3/2024", "March 2024", "März"), a day ("2024-03-15", "15.03.2024", "15.3.24", "3/15/2024" in
//! English, "15 March 2024") or "today" in the current language. Dotted and dashed dates are day first, slashed
//! ones month first in English (day first elsewhere); a missing year is the current one, a two-digit year lies in
//! 1970..2069. Month names match the language's (and English) by their first three letters.

use super::calendar::start_of_day;
use chrono::{Datelike, Months, NaiveDate};

/// The month names matched besides the language's own.
const ENGLISH_MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// The period `text` names as local times `start..end`; `None` when it names none. `months` are the language's
/// month names, `today_word` its word for today, `now` the current time.
pub fn parse(text: &str, months: &[&str; 12], today_word: &str, now: i64) -> Option<(i64, i64)> {
    let text = text.trim().to_lowercase();
    let today = super::calendar::local(now)?.date_naive();
    if text.is_empty() {
        return None;
    }
    if text == today_word.to_lowercase() || text == "today" {
        return Some(day(today));
    }
    let english = crate::i18n::language().code() == "en";
    let mut numbers: Vec<(u32, usize)> = Vec::new();
    let mut month_name = None;
    for word in text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        if let Ok(n) = word.parse::<u32>() {
            numbers.push((n, word.len()));
        } else {
            month_name = Some(month_of(word, months)?);
        }
    }
    let slash = text.contains('/');
    let year = |(n, len): (u32, usize)| -> Option<i32> {
        match len {
            4 => Some(n as i32),
            1 | 2 => Some(if n < 70 { 2000 + n as i32 } else { 1900 + n as i32 }),
            _ => None,
        }
    };
    if let Some(m) = month_name {
        return match numbers.as_slice() {
            [] => month(today.year(), m),
            [y] if y.1 == 4 => month(y.0 as i32, m),
            [d] => date(today.year(), m, d.0).map(day),
            [d, y] | [y, d] if y.1 == 4 => date(y.0 as i32, m, d.0).map(day),
            _ => None,
        };
    }
    let month_first = slash && english;
    match numbers.as_slice() {
        [y] if y.1 == 4 => year_range(y.0 as i32),
        // "2024-03" and "03.2024".
        [y, m] if y.1 == 4 => month(y.0 as i32, m.0),
        [m, y] if y.1 == 4 => month(y.0 as i32, m.0),
        [y, m, d] if y.1 == 4 => date(y.0 as i32, m.0, d.0).map(day),
        [a, b, y] => {
            let (d, m) = if month_first { (b.0, a.0) } else { (a.0, b.0) };
            date(year(*y)?, m, d).map(day)
        }
        // "15.3." in the current year.
        [a, b] if !slash || !english => date(today.year(), b.0, a.0).map(day),
        [a, b] => date(today.year(), a.0, b.0).map(day),
        _ => None,
    }
}

/// The month (1-based) whose name starts like `word` (three letters at least).
fn month_of(word: &str, months: &[&str; 12]) -> Option<u32> {
    if word.chars().count() < 3 {
        return None;
    }
    let matches = |name: &str| name.to_lowercase().starts_with(word);
    (0..12).find(|&m| matches(months[m]) || matches(ENGLISH_MONTHS[m])).map(|m| m as u32 + 1)
}

fn date(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y, m, d)
}

fn day(d: NaiveDate) -> (i64, i64) {
    let start = start_of_day(d);
    (start, d.succ_opt().map_or(start + 86_400, start_of_day))
}

fn month(y: i32, m: u32) -> Option<(i64, i64)> {
    let first = date(y, m, 1)?;
    let next = first.checked_add_months(Months::new(1))?;
    Some((start_of_day(first), start_of_day(next)))
}

fn year_range(y: i32) -> Option<(i64, i64)> {
    let first = date(y, 1, 1)?;
    Some((start_of_day(first), start_of_day(date(y + 1, 1, 1)?)))
}
