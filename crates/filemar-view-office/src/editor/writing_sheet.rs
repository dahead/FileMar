//! The sheet of a task or a project to write on ([`SheetEditor`]): its pins above, the title and the notes, and at the
//! right edge symbols for all the rest. A symbol folds out what can be chosen for it ([`Drawer`]). A new task on which nothing was written
//! is gone again when the sheet is put back.

use super::Writing;
use super::parts::{Choice, MonthPicker, PAPER, PickDay, Symbol, button, text_button};
use super::subject::{Subject, Written};
use crate::board::loose_spot;
use crate::board::paper::{INK, RED, SOFT_INK, card_paper, frame_color};
use crate::clockwork;
use crate::dates::short_day;
use crate::keeper::keeper;
use crate::model::{
    Appointment, ChangeId, ClockTime, MonthDay, Note, Notes, Office, ProjectId, Recurrence, Reminder, Schedule, Status,
    Task, TimeSlot, Title, WorkingHours,
};
use crate::wording::{length_text, status_name};
use filemar_audio::sound::Sound;
use filemar_core::tags::{ItemTags, TagChange, TagList};
use filemar_fs::day::Day;
use filemar_fs::tags::TagId;
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::color::{RgbExt, hex_alpha};
use filemar_ui_base::geom::{V2, v2};
use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    WeakEntity, Window, div, px,
};
use gpui_text_input::{ForwardedKey, InputEvent, TextInput};
use std::rc::Rc;
use std::time::Duration;

/// The size it is laid out in, in pixels.
pub(super) const SIZE: V2 = v2(430.0, 470.0);
/// The width of the strip with the symbols.
const RAIL: f32 = 68.0;

/// What a symbol folds out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drawer {
    /// The project a task belongs to.
    Project,
    Status,
    Day,
    Time,
    Due,
    Reminder,
    Recurrence,
}

impl Drawer {
    /// Those on the sheet of `subject`.
    fn of(subject: Subject) -> &'static [Drawer] {
        match subject {
            Subject::Task(_) => &[
                Drawer::Project,
                Drawer::Status,
                Drawer::Day,
                Drawer::Time,
                Drawer::Due,
                Drawer::Reminder,
                Drawer::Recurrence,
            ],
            Subject::Project(_) => &[Drawer::Status, Drawer::Due],
        }
    }

    fn symbol(self, status: Status) -> Symbol {
        match self {
            Drawer::Project => Symbol::Project,
            Drawer::Status => Symbol::Status(status),
            Drawer::Day => Symbol::Day,
            Drawer::Time => Symbol::Time,
            Drawer::Due => Symbol::Due,
            Drawer::Reminder => Symbol::Reminder,
            Drawer::Recurrence => Symbol::Recurrence,
        }
    }

    /// What is set, for below the symbol.
    fn value(self, written: &Written, task: Option<&Task>, office: &Office) -> Option<String> {
        let appointment = task.and_then(|task| task.schedule.appointment());
        match self {
            Drawer::Project => Some(office.project(task?.project()?)?.name.to_string()),
            Drawer::Status => (written.status != Status::None).then(|| status_name(written.status).to_owned()),
            Drawer::Day => appointment.map(|a| short_day(a.day())),
            Drawer::Time => appointment?.slot.map(|slot| slot.start().to_string()),
            Drawer::Due => written.due.map(short_day),
            Drawer::Reminder => appointment?.reminder.map(|reminder| t(reminder_name(reminder)).to_owned()),
            Drawer::Recurrence => appointment?.recurrence.map(|recurrence| t(recurrence_name(recurrence)).to_owned()),
        }
    }
}

fn reminder_name(reminder: Reminder) -> &'static str {
    match reminder {
        Reminder::AtStart => tr_mark!("office.remind_at_start"),
        Reminder::QuarterHourBefore => tr_mark!("office.remind_quarter_hour"),
        Reminder::HourBefore => tr_mark!("office.remind_hour"),
        Reminder::DayBefore => tr_mark!("office.remind_day"),
    }
}

fn recurrence_name(recurrence: Recurrence) -> &'static str {
    match recurrence {
        Recurrence::Daily => tr_mark!("office.repeat_daily"),
        Recurrence::WorkDays => tr_mark!("office.repeat_work_days"),
        Recurrence::Weekly => tr_mark!("office.repeat_weekly"),
        Recurrence::Monthly(_) => tr_mark!("office.repeat_monthly"),
    }
}

/// A field for a note, with what hears of its changes.
struct NoteField {
    input: Entity<TextInput>,
    _written: Subscription,
}

pub(super) struct SheetEditor {
    subject: Subject,
    change: ChangeId,
    hours: WorkingHours,
    tags: TagList,
    title: Entity<TextInput>,
    /// One for each note, and an empty one at the end for the next.
    notes: Vec<NoteField>,
    time: Entity<TextInput>,
    drawer: Option<Drawer>,
    /// A day of the month a drawer with days shows.
    month: Day,
    writing: Writing,
    _written: [Subscription; 2],
}

impl SheetEditor {
    pub(super) fn new(
        subject: Subject,
        change: ChangeId,
        hours: WorkingHours,
        tags: TagList,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SheetEditor {
        let office = keeper(cx).office(cx);
        let task = subject.task().and_then(|id| office.task(id));
        let slot = task.and_then(|task| task.schedule.appointment()?.slot);
        let written = subject.written(office);
        let title = written.as_ref().map(|written| written.title.clone()).unwrap_or_default();
        let notes: Vec<String> = written.iter().flat_map(|w| w.notes.iter().map(Note::to_string)).collect();
        let time = slot.map(|slot| slot.start().to_string()).unwrap_or_default();

        let title = field(title, subject.title_hint(), window, cx);
        let time = field(time, t("office.time_hint"), window, cx);
        let heard =
            [cx.subscribe_in(&title, window, Self::title_written), cx.subscribe_in(&time, window, Self::time_written)];
        TextInput::focus(&title, window, cx);
        // A task that was made for this sheet goes with it when nothing was written.
        cx.on_release(|this, cx| {
            let subject = this.subject;
            keeper(cx).change(this.change, &mut |office| subject.discard_blank(office), cx);
        })
        .detach();
        let mut editor = SheetEditor {
            subject,
            change,
            hours,
            tags,
            title,
            notes: Vec::new(),
            time,
            drawer: None,
            month: Day::today().unwrap_or(Day::of_date(chrono::NaiveDate::default())),
            writing: Writing::default(),
            _written: heard,
        };
        for (index, note) in notes.into_iter().chain([String::new()]).enumerate() {
            editor.insert_note(index, note, window, cx);
        }
        editor
    }

    pub(super) fn subject(&self) -> Subject {
        self.subject
    }

    pub(super) fn writing(&self, cx: &App) -> Writing {
        if self.subject.is_there(keeper(cx).office(cx)) { self.writing } else { Writing::Done }
    }

    fn finish(&mut self, writing: Writing, window: &mut Window) {
        self.writing = writing;
        window.refresh();
    }

    /// Esc: folds in what is folded out, then puts the sheet back.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer.take().is_some() {
            TextInput::focus(&self.title, window, cx);
            cx.notify();
        } else {
            self.finish(Writing::Done, window);
        }
    }

    /// Changes the task in the office; a project's sheet has none.
    fn edit(&self, cx: &mut Context<Self>, f: impl Fn(&mut Task)) {
        let Some(id) = self.subject.task() else { return };
        self.edit_office(cx, |office| {
            if let Some(task) = office.task_mut(id) {
                f(task);
            }
        });
    }

    fn edit_office(&self, cx: &mut Context<Self>, mut f: impl FnMut(&mut Office)) {
        keeper(cx).change(self.change, &mut f, cx);
        cx.notify();
    }

    fn title_written(
        &mut self,
        input: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Changed => {
                let title = Title::parse(input.read(cx).text());
                let subject = self.subject;
                self.edit_office(cx, |office| subject.set_title(office, title.clone()));
            }
            InputEvent::Submit | InputEvent::Key(ForwardedKey::Down | ForwardedKey::Tab) => {
                self.focus_note(0, window, cx);
            }
            InputEvent::Cancel => self.cancel(window, cx),
            InputEvent::Blur | InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste => {}
        }
    }

    fn time_written(
        &mut self,
        input: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Changed => {
                let text = input.read(cx).text().to_owned();
                self.set_time(&text, cx);
            }
            // Folds the drawer in and leads back to the title.
            InputEvent::Submit | InputEvent::Cancel | InputEvent::Key(ForwardedKey::Tab) => self.cancel(window, cx),
            InputEvent::Blur | InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste => {}
        }
    }

    fn insert_note(&mut self, at: usize, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = field(text, t("office.add_note"), window, cx);
        let written = cx.subscribe_in(&input, window, Self::note_written);
        self.notes.insert(at, NoteField { input, _written: written });
    }

    fn note_written(
        &mut self,
        input: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.notes.iter().position(|note| note.input == *input) else { return };
        match event {
            InputEvent::Changed => {
                if at + 1 == self.notes.len() && !input.read(cx).text().is_empty() {
                    self.insert_note(at + 1, String::new(), window, cx);
                }
                self.write_notes(cx);
            }
            InputEvent::Submit => {
                // In the empty line at the end there is nothing to go on from.
                if at + 1 < self.notes.len() {
                    if at + 2 < self.notes.len() {
                        self.insert_note(at + 1, String::new(), window, cx);
                    }
                    self.focus_note(at + 1, window, cx);
                    cx.notify();
                }
            }
            InputEvent::Cancel => self.cancel(window, cx),
            InputEvent::Key(ForwardedKey::Down | ForwardedKey::Tab) => self.focus_note(at + 1, window, cx),
            InputEvent::Key(ForwardedKey::Up) | InputEvent::BackTab => match at.checked_sub(1) {
                Some(before) => self.focus_note(before, window, cx),
                None => TextInput::focus(&self.title, window, cx),
            },
            InputEvent::Blur | InputEvent::Key(_) | InputEvent::Paste => {}
        }
    }

    fn focus_note(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.notes.get(at) {
            TextInput::focus(&note.input, window, cx);
        }
    }

    fn write_notes(&self, cx: &mut Context<Self>) {
        let mut notes = Notes::default();
        for note in self.notes.iter().filter_map(|note| Note::parse(note.input.read(cx).text())) {
            notes.push(note);
        }
        let subject = self.subject;
        self.edit_office(cx, |office| subject.set_notes(office, notes.clone()));
    }

    /// Backspace in an empty note takes its line away.
    fn note_key(&mut self, at: usize, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        const BACKSPACE: &str = "backspace";
        let is_last = at + 1 == self.notes.len();
        let empty = self.notes.get(at).is_some_and(|note| note.input.read(cx).text().is_empty());
        if event.keystroke.key != BACKSPACE || !empty {
            return;
        }
        cx.stop_propagation();
        if !is_last {
            self.notes.remove(at);
        }
        match at.checked_sub(1) {
            Some(before) => self.focus_note(before, window, cx),
            None => TextInput::focus(&self.title, window, cx),
        }
        cx.notify();
    }

    /// The day a task without one gets when something is set that needs a day.
    fn needed_day(&self) -> Day {
        Day::today().unwrap_or(self.month)
    }

    /// Changes the task's appointment; one without a day is planned for today.
    fn edit_appointment(&self, cx: &mut Context<Self>, f: impl Fn(&mut Appointment)) {
        let today = self.needed_day();
        self.edit(cx, |task| {
            let mut appointment = task.schedule.appointment().unwrap_or(Appointment::new(today));
            f(&mut appointment);
            task.schedule = Schedule::Planned(appointment);
        });
    }

    /// Takes over the typed time; an empty field is no time, and one that is none yet changes nothing.
    fn set_time(&self, text: &str, cx: &mut Context<Self>) {
        const USUAL: u16 = 60;
        let is_planned = self.read(cx, |task| task.schedule.appointment().is_some()).unwrap_or(false);
        if text.trim().is_empty() {
            if is_planned {
                self.edit_appointment(cx, |a| a.slot = None);
            }
        } else if let Some(start) = ClockTime::typed(text) {
            self.edit_appointment(cx, |a| {
                a.slot = match a.slot {
                    Some(slot) => Some(slot.starting_at(start)),
                    None => TimeSlot::new(start, USUAL).or_else(|_| TimeSlot::new(start, 1)).ok(),
                };
            });
        }
    }

    fn read<R>(&self, cx: &App, f: impl FnOnce(&Task) -> R) -> Option<R> {
        self.subject.task().and_then(|id| keeper(cx).office(cx).task(id)).map(f)
    }

    fn open_drawer(&mut self, drawer: Drawer, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer = if self.drawer == Some(drawer) { None } else { Some(drawer) };
        let shown = match drawer {
            Drawer::Due => self.subject.written(keeper(cx).office(cx)).and_then(|written| written.due),
            Drawer::Day | Drawer::Time | Drawer::Reminder | Drawer::Recurrence | Drawer::Project | Drawer::Status => {
                self.read(cx, |task| task.schedule.day()).flatten()
            }
        };
        self.month = shown.unwrap_or_else(|| self.needed_day());
        if self.drawer == Some(Drawer::Time) {
            TextInput::focus(&self.time, window, cx);
        }
        cx.notify();
    }

    /// Folds in after a choice.
    fn chosen(&mut self, cx: &mut Context<Self>) {
        self.drawer = None;
        cx.notify();
    }

    fn drawer(&self, drawer: Drawer, written: &Written, task: Option<&Task>, cx: &mut Context<Self>) -> AnyElement {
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
            let color = div().flex_none().size(px(COLOR)).bg(frame_color(&project.tags, &self.tags));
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
            let spot = loose_spot(office);
            if let Some(task) = office.task_mut(id) {
                task.schedule = match day {
                    Some(day) => task.schedule.moved_to(day),
                    // One of a project hangs on its board anyway.
                    None if task.project().is_some() => Schedule::OnProject,
                    None => Schedule::Loose(spot),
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

    /// One pin of each tag; those stuck in the sheet stand out.
    fn pins(&self, tags: &ItemTags, cx: &mut Context<Self>) -> Div {
        const HEAD: f32 = 16.0;
        let pins = self.tags.iter().enumerate().map(|(index, def)| {
            let tag: TagId = def.id();
            let stuck = tags.contains(&tag);
            let switch = cx.listener(move |this: &mut Self, _, _, cx| {
                let (subject, change) = (this.subject, TagChange::Toggle(tag.clone()));
                this.edit_office(cx, |office| subject.change_tags(office, &change));
            });
            let color = def.color.to_rgba();
            let head = div().size(px(HEAD)).rounded_full().bg(color).border_2();
            let head =
                if stuck { head.border_color(INK) } else { head.border_color(gpui::transparent_black()).opacity(0.45) };
            button(("pin", index), Choice::Open, switch).p(px(4.0)).child(head)
        });
        div().flex().flex_wrap().children(pins)
    }

    fn rail(&self, written: &Written, task: Option<&Task>, cx: &mut Context<Self>) -> Div {
        let office = keeper(cx).office(cx);
        let symbols = Drawer::of(self.subject).iter().copied().enumerate().map(|(index, drawer)| {
            let open = cx.listener(move |this: &mut Self, _, window, cx| this.open_drawer(drawer, window, cx));
            let value = drawer.value(written, task, office);
            let color = if value.is_some() { INK } else { hex_alpha(0x50463A, 0.6) };
            let value = value
                .map(|text| div().max_w(px(RAIL - 6.0)).truncate().text_size(px(11.0)).child(SharedString::from(text)));
            button(("symbol", index), Choice::of(self.drawer == Some(drawer)), open)
                .flex_col()
                .w_full()
                .min_h(px(46.0))
                .child(drawer.symbol(written.status).element(color))
                .children(value)
        });
        let discard = cx.listener(|this: &mut Self, _, window, cx| {
            keeper(cx).throw_away(this.subject.sheet(), this.change, cx);
            clockwork::play(Sound::Crumple, cx);
            this.finish(Writing::Done, window);
        });
        let favorite = self.subject.project().and_then(|id| office.project(id)).map(|project| {
            let (id, on) = (project.id(), project.favorite);
            let switch = cx.listener(move |this: &mut Self, _, _, cx| {
                this.edit_office(cx, |office| {
                    if let Some(project) = office.project_mut(id) {
                        project.favorite = !on;
                    }
                });
            });
            let color = if on { RED } else { hex_alpha(0x50463A, 0.6) };
            button("favorite", Choice::Open, switch).w_full().h(px(46.0)).child(Symbol::Favorite.element(color))
        });
        div()
            .flex_none()
            .w(px(RAIL))
            .p(px(3.0))
            .flex()
            .flex_col()
            .bg(hex_alpha(0x000000, 0.035))
            .children(symbols)
            .children(favorite)
            .child(div().flex_1())
            .child(button("bin", Choice::Open, discard).w_full().h(px(40.0)).child(Symbol::Bin.element(SOFT_INK)))
    }

    fn note_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.notes.iter().enumerate().map(|(at, note)| {
            let key = cx.listener(move |this: &mut Self, event: &KeyDownEvent, window, cx| {
                this.note_key(at, event, window, cx);
            });
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .capture_key_down(key)
                .child(div().flex_none().text_color(SOFT_INK).child("–"))
                .child(underlined(&note.input).flex_1().min_w_0())
        });
        div().id("notes").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(3.0)).children(rows)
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

/// A text field with `text` in it that tells of the keys leading out of it.
fn field(text: String, hint: &'static str, window: &mut Window, cx: &mut Context<SheetEditor>) -> Entity<TextInput> {
    cx.new(|cx| {
        let mut input = TextInput::new(window, cx).with_placeholder(hint);
        input.options_mut().forward_keys = true;
        input.set_text(text, cx);
        input
    })
}

/// A field on a ruled line of the paper.
fn underlined(input: &Entity<TextInput>) -> Div {
    div().h(px(28.0)).flex().items_center().border_b_1().border_color(hex_alpha(0x000000, 0.16)).child(input.clone())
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

impl Render for SheetEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        const BORDER: f32 = 4.0;
        let office = keeper(cx).office(cx);
        // One that was thrown away is put back before the next frame.
        let Some(written) = self.subject.written(office) else { return div() };
        let task = self.subject.task().and_then(|id| office.task(id)).cloned();
        let frame = frame_color(&written.colors, &self.tags);
        let drawer = self.drawer.map(|drawer| {
            div().rounded(px(4.0)).bg(hex_alpha(0xFFFFFF, 0.55)).p(px(6.0)).child(self.drawer(
                drawer,
                &written,
                task.as_ref(),
                cx,
            ))
        });
        let title = underlined(&self.title).h(px(36.0)).text_size(px(19.0)).font_weight(FontWeight::SEMIBOLD);
        let body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(14.0))
            .child(self.pins(&written.tags, cx))
            .child(title.flex_none())
            .children(drawer)
            .child(self.note_rows(cx));
        div()
            .size_full()
            .occlude()
            .flex()
            .bg(card_paper(frame))
            .border(px(BORDER))
            .border_color(frame)
            .text_color(INK)
            .text_size(px(14.0))
            .child(body)
            .child(self.rail(&written, task.as_ref(), cx))
    }
}
