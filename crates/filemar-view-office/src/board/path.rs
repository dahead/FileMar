//! The way to what hangs on the board, as the strip above it names it ([`PathStep`]).

use crate::dates::{long_day, month_name, week_number};
use crate::model::{Page, Project, Step, WorkingHours};
use filemar_i18n::tf;

/// The room a step takes on the strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StepLength {
    Short,
    /// All that is left.
    Rest,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PathStep {
    pub(super) name: String,
    pub(super) length: StepLength,
    /// The calendar's page it leads to; `None`: the board that hangs there.
    pub(super) page: Option<Page>,
}

impl PathStep {
    fn of(step: Step, hours: &WorkingHours) -> PathStep {
        /// The day of the week that decides about its number.
        const MIDWEEK: i32 = 3;
        let (name, length) = match step {
            Step::Year(at) => (at.year().number().to_string(), StepLength::Short),
            Step::Month(at) => (month_name(at).to_owned(), StepLength::Short),
            Step::Week(at) => {
                let middle = hours.week_of(at).first().plus(MIDWEEK);
                (tf!("office.week_number", week_number(middle)), StepLength::Short)
            }
            Step::Day(at) => (long_day(at), StepLength::Rest),
        };
        PathStep { name, length, page: Some(step.page()) }
    }
}

/// The way to a page of the calendar.
pub(super) fn to_page(page: Page, hours: &WorkingHours) -> Vec<PathStep> {
    page.path().into_iter().map(|step| PathStep::of(step, hours)).collect()
}

/// The way to a project's board, from the month the calendar is turned to.
pub(super) fn to_project(project: &Project, page: Page, hours: &WorkingHours) -> Vec<PathStep> {
    let from = [Step::Year(page.at), Step::Month(page.at)];
    let mut steps: Vec<PathStep> = from.into_iter().map(|step| PathStep::of(step, hours)).collect();
    steps.push(PathStep { name: project.name.to_string(), length: StepLength::Rest, page: None });
    steps
}
