//! What the office calls things, in the user's language.

use crate::model::{Status, Title};
use filemar_i18n::{t, tf, tr_mark};
use std::time::Duration;

pub(crate) fn status_name(status: Status) -> &'static str {
    t(match status {
        Status::None => tr_mark!("office.status_none"),
        Status::Planned => tr_mark!("office.status_planned"),
        Status::InProgress => tr_mark!("office.status_in_progress"),
        Status::Waiting => tr_mark!("office.status_waiting"),
        Status::Paused { .. } => tr_mark!("office.status_paused"),
        Status::Done => tr_mark!("office.status_done"),
    })
}

/// A length of time: minutes below an hour, else hours, with minutes where it is no whole number of them.
pub(crate) fn length_text(length: Duration) -> String {
    const MINUTE: u64 = 60;
    let minutes = length.as_secs() / MINUTE;
    match (minutes / MINUTE, minutes % MINUTE) {
        (0, minutes) => tf!("office.minutes", minutes),
        (hours, 0) => tf!("office.hours", hours),
        (hours, minutes) => tf!("office.hours", format!("{hours}:{minutes:02}")),
    }
}

/// The name of a project the user gave none.
pub(crate) fn unnamed_project() -> Title {
    /// For a translation that left it out.
    const FALLBACK: &str = "?";
    let name = Title::parse(t("office.new_project")).or_else(|| Title::parse(FALLBACK));
    name.expect("the fallback is a title")
}
