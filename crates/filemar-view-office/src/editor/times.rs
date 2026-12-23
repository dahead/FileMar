//! The time worked on a project, to add to and to correct ([`TimesEditor`]).

use super::Writing;
use super::parts::{Choice, button, text_button};
use crate::board::paper::{INK, PAPER, RED, SOFT_INK};
use crate::dates::long_day;
use crate::keeper::keeper;
use crate::model::{ChangeId, Correction, Project, ProjectId, TimeEntry, TimeEntryId, TimeSheet, WorkTime};
use crate::paper_font::paper_font;
use crate::wording::length_text;
use filemar_fs::day::Day;
use filemar_i18n::t;
use filemar_ui_base::color::hex_alpha;
use filemar_ui_base::geom::{V2, v2};
use gpui::{
    App, Context, FocusHandle, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::time::Duration;

/// The size it is laid out in, in pixels.
pub(super) const SIZE: V2 = v2(400.0, 420.0);

pub(super) struct TimesEditor {
    project: ProjectId,
    change: ChangeId,
    focus: FocusHandle,
    writing: Writing,
}

impl TimesEditor {
    pub(super) fn new(project: ProjectId, window: &mut Window, cx: &mut Context<Self>) -> TimesEditor {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        TimesEditor { project, change: ChangeId::new(), focus, writing: Writing::default() }
    }

    pub(super) fn writing(&self, cx: &App) -> Writing {
        match keeper(cx).office(cx).project(self.project) {
            Some(_) => self.writing,
            None => Writing::Done,
        }
    }

    fn edit(&self, cx: &mut Context<Self>, f: impl Fn(&mut TimeSheet)) {
        let id = self.project;
        let mut edit = |office: &mut crate::model::Office| {
            if let Some(project) = office.project_mut(id) {
                f(&mut project.times);
            }
        };
        keeper(cx).change(self.change, &mut edit, cx);
        cx.notify();
    }

    fn add_today(&self, cx: &mut Context<Self>) {
        /// What a new entry starts with, to be corrected from there.
        const USUAL: Duration = Duration::from_secs(30 * 60);
        if let (Some(today), Some(worked)) = (Day::today(), WorkTime::new(USUAL)) {
            // Made once, so that the change does the same when it runs again.
            let entry = TimeEntry::new(today, worked);
            self.edit(cx, |times| times.add(entry));
        }
    }

    fn row(&self, index: usize, entry: &TimeEntry, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id: TimeEntryId = entry.id();
        let step = |name: &'static str, text: &'static str, correction: Correction| {
            let correct = cx.listener(move |this: &mut Self, _, _, cx| {
                this.edit(cx, |times| _ = times.correct(id, correction));
            });
            button((name, index), Choice::Open, correct).size(px(28.0)).text_size(px(18.0)).child(text)
        };
        let (less, more) = (step("less", "−", Correction::Less), step("more", "+", Correction::More));
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(32.0))
            .border_b_1()
            .border_color(hex_alpha(0x000000, 0.1))
            .child(div().flex_1().min_w_0().truncate().child(long_day(entry.day())))
            .child(less)
            .child(div().w(px(84.0)).flex().justify_center().child(length_text(entry.worked().duration())))
            .child(more)
    }

    fn sheet(&self, project: &Project, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut entries: Vec<&TimeEntry> = project.times.iter().collect();
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.day()));
        let rows: Vec<_> = entries.into_iter().enumerate().map(|(index, entry)| self.row(index, entry, cx)).collect();
        let head = div()
            .flex()
            .flex_none()
            .justify_between()
            .text_size(px(19.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(t("office.time_worked"))
            .child(div().text_color(RED).child(length_text(project.times.total())));
        let add = cx.listener(|this: &mut Self, _, _, cx| this.add_today(cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(16.0))
            .child(head)
            .child(div().flex_none().truncate().text_color(SOFT_INK).child(project.name.to_string()))
            .child(div().id("times").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().children(rows))
            .child(text_button("add-time", None, t("office.add_time"), Choice::Open, add))
    }
}

impl Render for TimesEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        const ESCAPE: &str = "escape";
        let project = keeper(cx).office(cx).project(self.project).cloned();
        let sheet = project.map(|project| self.sheet(&project, cx));
        let key = cx.listener(|this: &mut Self, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == ESCAPE {
                cx.stop_propagation();
                this.writing = Writing::Done;
                window.refresh();
            }
        });
        div()
            .size_full()
            .occlude()
            .font_family(paper_font(window))
            .track_focus(&self.focus)
            .on_key_down(key)
            .bg(PAPER)
            .text_color(INK)
            .text_size(px(14.0))
            .children(sheet)
    }
}
