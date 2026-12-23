//! What the symbols on a sheet fold out ([`Drawer`]): all that can be chosen for it.

use super::{Drawer, SheetEditor, underlined};
use crate::badge::project_color;
use crate::board::paper::SOFT_INK;
use crate::editor::Writing;
use crate::editor::parts::{Choice, MonthPicker, PAPER, PickDay, Symbol, button, text_button};
use crate::editor::subject::Written;
use crate::keeper::keeper;
use crate::model::{Appointment, MonthDay, ProjectId, Recurrence, Reminder, Schedule, Status, Task, TimeSlot};
use crate::wording::{length_text, status_name};
use filemar_fs::day::Day;
use filemar_i18n::{t, tr_mark};
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};
use std::rc::Rc;
use std::time::Duration;

impl SheetEditor {
    pub(super) fn drawer(
        &self,
        drawer: Drawer,
        written: &Written,
        task: Option<&Task>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let appointment = task.and_then(|task| task.schedule.appointment());
        match drawer {
            Drawer::Project => self.project_drawer(task.and_then(Task::project), cx),
            Drawer::Status => self.status_drawer(written.status, cx),
            Drawer::Day => self.days(appointment.map(Appointment::day), t("office.no_day"), Self::set_day, cx),
            Drawer::Time => self.time_drawer(appointment, cx),
            Drawer::Due => self.days(written.due, t("office.not_due"), Self::set_due, cx),
            Drawer::Reminder => {
                let reminders =
                    [Reminder::AtStart, Reminder::QuarterHourBefore, Reminder::HourBefore, Reminder::DayBefore];
                let set = appointment.and_then(|a| a.reminder);
                let choices = choices(&reminders, |r| t(reminder_name(r)), t("office.no_reminder"));
                options(choices, set, |this, reminder, cx| this.edit_appointment(cx, |a| a.reminder = reminder), cx)
            }
            Drawer::Recurrence => {
                let day = appointment.map_or_else(|| self.needed_day(), Appointment::day);
                let recurrences = [
                    Recurrence::Daily,
                    Recurrence::WorkDays,
                    Recurrence::Weekly,
                    Recurrence::Monthly(MonthDay::of(day)),
                ];
                let set = appointment.and_then(|a| a.recurrence);
                let choices = choices(&recurrences, |r| t(recurrence_name(r)), t("office.no_repeat"));
                options(choices, set, |this, to, cx| this.edit_appointment(cx, |a| a.recurrence = to), cx)
            }
        }
    }

    /// The projects to put the task into, and the way to the board of the one it is in.
    fn project_drawer(&self, set: Option<ProjectId>, cx: &mut Context<Self>) -> AnyElement {
        const COLOR: f32 = 12.0;
        let assign = |project: Option<ProjectId>| {
            cx.listener(move |this: &mut Self, _, _, cx| {
                let Some(task) = this.subject.task() else { return };
                // A project that is gone meanwhile takes no task.
                this.edit_office(cx, |office| _ = office.assign(task, project));
                this.chosen(cx);
            })
        };
        let none = text_button("no-project", None, t("office.no_project"), Choice::of(set.is_none()), assign(None));
        let office = keeper(cx).office(cx);
        let projects = office.projects_by_rank().into_iter().enumerate().map(|(index, project)| {
            let id = project.id();
            let color = div().flex_none().size(px(COLOR)).bg(project_color(project, &self.tags));
            button(("project", index), Choice::of(set == Some(id)), assign(Some(id)))
                .max_w_full()
                .h(px(28.0))
                .px(px(8.0))
                .gap(px(6.0))
                .child(color)
                .child(div().min_w_0().truncate().child(project.name.to_string()))
        });
        let projects = div().id("projects").max_h(px(190.0)).overflow_y_scroll().child(pick_row().children(projects));
        let open = set.map(|project| {
            let open = cx.listener(move |this: &mut Self, _, window, _| this.finish(Writing::Leads(project), window));
            text_button("open-project", Some(Symbol::Project), t("office.open_project"), Choice::Open, open)
        });
        div().flex().flex_col().items_start().child(none).child(projects).children(open).into_any_element()
    }

    fn status_drawer(&self, set: Status, cx: &mut Context<Self>) -> AnyElement {
        let paused_until = match set {
            Status::Paused { until } => Some(until),
            _ => None,
        };
        let statuses = [
            Status::None,
            Status::Planned,
            Status::InProgress,
            Status::Waiting,
            Status::Paused { until: paused_until.flatten() },
            Status::Done,
        ];
        let buttons = statuses.into_iter().enumerate().map(|(index, status)| {
            let choose = cx.listener(move |this: &mut Self, _, _, cx| {
                this.set_status(status, cx);
                // A pause may end on a day, which is picked next.
                if !status.is_paused() {
                    this.chosen(cx);
                }
            });
            let choice = Choice::of(status == set);
            text_button(("status", index), Some(Symbol::Status(status)), status_name(status), choice, choose)
        });
        let buttons: Vec<_> = buttons.collect();
        let until = paused_until.map(|until| {
            div()
                .flex()
                .flex_col()
                .child(div().pt(px(4.0)).text_color(SOFT_INK).child(t("office.paused_until")))
                .child(self.days(until, t("office.paused_open"), Self::set_pause_end, cx))
        });
        div().flex().flex_col().child(pick_row().children(buttons)).children(until).into_any_element()
    }

    fn set_status(&self, status: Status, cx: &mut Context<Self>) {
        let (subject, hours) = (self.subject, self.hours.clone());
        self.edit_office(cx, |office| subject.set_status(office, status, &hours));
    }

    fn set_pause_end(&mut self, until: Option<Day>, cx: &mut Context<Self>) {
        self.set_status(Status::Paused { until }, cx);
        self.chosen(cx);
    }

    fn set_day(&mut self, day: Option<Day>, cx: &mut Context<Self>) {
        let Some(id) = self.subject.task() else { return };
        self.edit_office(cx, |office| {
            if let Some(task) = office.task_mut(id) {
                task.schedule = match day {
                    Some(day) => task.schedule.moved_to(day),
                    None => Schedule::Undated,
                };
            }
        });
        self.chosen(cx);
    }

    fn set_due(&mut self, day: Option<Day>, cx: &mut Context<Self>) {
        let subject = self.subject;
        self.edit_office(cx, |office| subject.set_due(office, day));
        self.chosen(cx);
    }

    /// A month to pick a day from for `set`.
    fn days(
        &self,
        picked: Option<Day>,
        none: &'static str,
        set: fn(&mut Self, Option<Day>, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.weak_entity();
        let turned = this.clone();
        let pick: PickDay = Rc::new(move |day, _, cx| {
            // The sheet may be put back already.
            let _ = this.update(cx, |this, cx| set(this, day, cx));
        });
        let turn = Rc::new(move |month: Day, _: &mut Window, cx: &mut App| show_month(&turned, month, cx));
        MonthPicker { month: self.month, picked, hours: &self.hours, inks: PAPER, none: none.into(), pick, turn }
            .element()
            .into_any_element()
    }

    fn time_drawer(&self, appointment: Option<Appointment>, cx: &mut Context<Self>) -> AnyElement {
        /// The lengths to choose from, in minutes.
        const LENGTHS: [u16; 6] = [15, 30, 60, 90, 120, 180];
        const MINUTE: u64 = 60;
        let slot = appointment.and_then(|a| a.slot);
        let hours = &self.hours;
        let start = hours.start_of(appointment.map_or(self.month, Appointment::day));
        let lengths = LENGTHS.into_iter().map(|minutes| {
            let set = cx.listener(move |this: &mut Self, _, _, cx| {
                this.edit_appointment(cx, |a| {
                    let start = a.slot.map_or(start, TimeSlot::start);
                    a.slot = TimeSlot::new(start, minutes).ok().or(a.slot);
                });
                this.show_time(cx);
            });
            let choice = Choice::of(slot.is_some_and(|slot| slot.minutes() == minutes));
            let length = Duration::from_secs(u64::from(minutes) * MINUTE);
            text_button(("length", usize::from(minutes)), None, length_text(length), choice, set)
        });
        let none = slot.map(|_| {
            let clear = cx.listener(|this: &mut Self, _, _, cx| {
                this.edit_appointment(cx, |a| a.slot = None);
                this.show_time(cx);
                this.chosen(cx);
            });
            text_button("no-time", None, t("office.no_time"), Choice::Open, clear)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(underlined(&self.time).w(px(90.0)))
            .child(pick_row().children(lengths).children(none))
            .into_any_element()
    }

    /// Writes the task's time into its field.
    fn show_time(&self, cx: &mut Context<Self>) {
        let slot = self.read(cx, |task| task.schedule.appointment()?.slot).flatten();
        let text = slot.map(|slot| slot.start().to_string()).unwrap_or_default();
        self.time.update(cx, |input, cx| input.set_text(text, cx));
    }
}

pub(super) fn reminder_name(reminder: Reminder) -> &'static str {
    match reminder {
        Reminder::AtStart => tr_mark!("office.remind_at_start"),
        Reminder::QuarterHourBefore => tr_mark!("office.remind_quarter_hour"),
        Reminder::HourBefore => tr_mark!("office.remind_hour"),
        Reminder::DayBefore => tr_mark!("office.remind_day"),
    }
}

pub(super) fn recurrence_name(recurrence: Recurrence) -> &'static str {
    match recurrence {
        Recurrence::Daily => tr_mark!("office.repeat_daily"),
        Recurrence::WorkDays => tr_mark!("office.repeat_work_days"),
        Recurrence::Weekly => tr_mark!("office.repeat_weekly"),
        Recurrence::Monthly(_) => tr_mark!("office.repeat_monthly"),
    }
}

/// Shows the month with `day`, if the sheet is still held.
fn show_month(editor: &WeakEntity<SheetEditor>, day: Day, cx: &mut App) {
    // The sheet may be put back already.
    let _ = editor.update(cx, |this, cx| {
        this.month = day;
        cx.notify();
    });
}

fn pick_row() -> Div {
    div().flex().flex_wrap().gap(px(2.0))
}

/// The choices of a drawer with their names, the first one for none.
fn choices<T: Copy>(all: &[T], name: impl Fn(T) -> &'static str, none: &'static str) -> Vec<(Option<T>, &'static str)> {
    std::iter::once((None, none)).chain(all.iter().map(|&value| (Some(value), name(value)))).collect()
}

/// The buttons of a drawer to choose one of `choices` from.
fn options<T: Copy + PartialEq + 'static>(
    choices: Vec<(Option<T>, &'static str)>,
    set: Option<T>,
    choose: fn(&SheetEditor, Option<T>, &mut Context<SheetEditor>),
    cx: &mut Context<SheetEditor>,
) -> AnyElement {
    let buttons = choices.into_iter().enumerate().map(|(index, (value, name))| {
        let click = cx.listener(move |this: &mut SheetEditor, _, _, cx| {
            choose(this, value, cx);
            this.chosen(cx);
        });
        text_button(("option", index), None, name, Choice::of(value == set), click)
    });
    pick_row().children(buttons).into_any_element()
}
