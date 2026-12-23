//! The sheet of a task or a project to write on ([`SheetEditor`]): what stands on it and how it is changed. How it looks is
//! up to [`task_sheet`] and [`project_card`]; what can be chosen for something is folded out ([`Drawer`]). A new task on
//! which nothing was written is gone again when the sheet is put back.

mod drawers;
mod project_card;
mod task_sheet;

use super::Writing;
use super::parts::{BUTTON_TEXT, RULE, WRITTEN_RULE};
use super::subject::Subject;
use crate::board::paper::INK;
use crate::clockwork;
use crate::keeper::keeper;
use crate::model::{
    Appointment, ChangeId, ClockTime, Note, Notes, Office, Schedule, Task, TimeSlot, Title, WorkingHours,
};
use crate::paper_font::paper_font;
use drawers::{recurrence_name, reminder_name};
use filemar_audio::sound::Sound;
use filemar_core::tags::{TagChange, TagList};
use filemar_fs::day::Day;
use filemar_fs::tags::TagId;
use filemar_i18n::t;
use gpui::{
    App, AppContext as _, ClickEvent, Context, Div, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, Rgba, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px, relative,
};
use gpui_text_input::{ForwardedKey, InputEvent, TextInput};

/// What is folded out to choose from.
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
    /// The day a project's pause ends.
    PauseEnd,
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
        let written = subject.written(office, &tags);
        let title = written.as_ref().map(|written| written.title.clone()).unwrap_or_default();
        let notes: Vec<String> = written.iter().flat_map(|w| w.notes.iter().map(Note::to_string)).collect();
        let time = slot.map(|slot| slot.start().to_string()).unwrap_or_default();

        let title = cx.new(|cx| {
            let input = field(title, subject.title_hint(), window, cx);
            // A task may need several lines, a project's name has the head of the card.
            match subject {
                Subject::Task(_) => input.paragraph(),
                Subject::Project(_) => input,
            }
        });
        let time = cx.new(|cx| field(time, t("office.time_hint"), window, cx));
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
        let input = cx.new(|cx| field(text, t("office.add_note"), window, cx).paragraph());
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
            Drawer::PauseEnd => None,
            Drawer::Due => self.subject.written(keeper(cx).office(cx), &self.tags).and_then(|written| written.due),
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

    /// What a click on the pin of `tag` does.
    fn switch_tag(&self, tag: TagId, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let (subject, change) = (self.subject, TagChange::Toggle(tag));
        cx.listener(move |this: &mut Self, _, _, cx| {
            this.edit_office(cx, |office| subject.change_tags(office, &change));
        })
    }

    /// What a click on the bin does.
    fn throw_away(&self, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(|this: &mut Self, _, window, cx| {
            keeper(cx).throw_away(this.subject.sheet(), this.change, cx);
            clockwork::play(Sound::Crumple, cx);
            this.finish(Writing::Done, window);
        })
    }

    /// The notes, each behind a bullet of `color`, and an empty line at the end for the next.
    fn note_rows(&self, color: Rgba, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const TEXT: f32 = 16.0;
        const BULLET: f32 = 8.0;
        let rows = self.notes.iter().enumerate().map(|(at, note)| {
            let key = cx.listener(move |this: &mut Self, event: &KeyDownEvent, window, cx| {
                this.note_key(at, event, window, cx);
            });
            ruled(&note.input, 1.5, RULE, window, cx)
                .flex_none()
                .items_start()
                .gap(px(10.0))
                .capture_key_down(key)
                .child(div().flex_none().size(px(BULLET)).mt(px(15.0)).bg(color))
                .child(div().flex().flex_1().min_w_0().py(px(8.0)).child(note.input.clone()))
        });
        let rows: Vec<_> = rows.collect();
        div()
            .id("notes")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .line_height(relative(1.35))
            .children(rows)
    }
}

/// A text field with `text` in it that tells of the keys leading out of it.
fn field(text: String, hint: &'static str, window: &mut Window, cx: &mut Context<TextInput>) -> TextInput {
    let mut input = TextInput::new(window, cx).with_placeholder(hint);
    let options = input.options_mut();
    options.forward_keys = true;
    options.placeholder_fades_text = true;
    input.set_text(text, cx);
    input
}

/// A row for `input` on a ruled line of the paper, which is blue while the user writes there.
fn ruled(input: &Entity<TextInput>, width: f32, color: Rgba, window: &Window, cx: &App) -> Div {
    let is_written = input.focus_handle(cx).is_focused(window);
    div().flex().border_b(px(width)).border_color(if is_written { WRITTEN_RULE } else { color })
}

impl Render for SheetEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let office = keeper(cx).office(cx);
        // One that was thrown away is put back before the next frame.
        let Some(written) = self.subject.written(office, &self.tags) else { return div() };
        let sheet = match self.subject {
            Subject::Task(id) => {
                office.task(id).cloned().map(|task| self.task_sheet(&written, &task, window, cx).into_any_element())
            }
            Subject::Project(id) => office
                .project(id)
                .cloned()
                .map(|project| self.project_card(&written, &project, window, cx).into_any_element()),
        };
        div()
            .size_full()
            .occlude()
            .font_family(paper_font(window))
            .text_color(INK)
            .text_size(px(BUTTON_TEXT))
            .children(sheet)
    }
}
