//! What the office calls things, in the user's language.

use crate::model::{Status, Stretch, TaskTally, Title};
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

pub(crate) fn stretch_name(stretch: Stretch) -> &'static str {
    t(match stretch {
        Stretch::Work => tr_mark!("office.stretch_work"),
        Stretch::ShortBreak => tr_mark!("office.stretch_short_break"),
        Stretch::LongBreak => tr_mark!("office.stretch_long_break"),
    })
}

/// What is said when the timer rings at the end of `stretch`.
pub(crate) fn stretch_over(stretch: Stretch) -> &'static str {
    t(match stretch {
        Stretch::Work => tr_mark!("office.work_over"),
        Stretch::ShortBreak | Stretch::LongBreak => tr_mark!("office.break_over"),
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

/// How many of the tasks are done.
pub(crate) fn tally_text(tasks: TaskTally) -> String {
    match tasks.all() {
        0 => t("office.no_tasks").to_owned(),
        all => tf!("office.tasks_done", tasks.done(), all),
    }
}

/// The name of a project the user gave none.
pub(crate) fn unnamed_project() -> Title {
    /// For a translation that left it out.
    const FALLBACK: &str = "?";
    let name = Title::parse(t("office.new_project")).or_else(|| Title::parse(FALLBACK));
    name.expect("the fallback is a title")
}
