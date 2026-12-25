//! The jobs view as an entity: the selected job, the shown order for the keyboard, the drawing.

use crate::app_state::settings_store::SettingsStore;
use crate::ops::card::ErrorsOf;
use crate::ops::{Operations, Task};
use crate::widgets::selectable::Selectable;
use filemar_core::keys::Key;
use filemar_core::step::Step;
use filemar_fs::transfer::JobId;
use filemar_i18n::t;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::surface::{Ground, Role, Surfaced as _};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    App, AppContext as _, BorrowAppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};

/// A row in the order shown: its job and its child index in the scroll container.
#[derive(Clone, Copy)]
struct RowSlot {
    job: JobId,
    child: usize,
}

pub(crate) struct JobsView {
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The selected job (keyboard).
    selected: Option<JobId>,
    /// The rows in the order shown (for the keyboard).
    order: Vec<RowSlot>,
    /// Error texts can be selected through it.
    selection: Entity<Selectable<ErrorsOf>>,
}

impl JobsView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        // Progress, new and finished jobs: the operation list changes, the view follows.
        cx.observe_global::<Operations>(|_, cx| cx.notify()).detach();
        JobsView {
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            selected: None,
            order: Vec::new(),
            selection: cx.new(Selectable::new),
        }
    }

    /// A press on the row of job `id`: it is selected and the view takes the focus.
    fn press(&mut self, id: JobId, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(id);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &e.keystroke;
        let m = ks.modifiers;
        if m.control || m.shift || m.platform {
            return;
        }
        let key = Key::of(ks);
        let handled = match (key, m.alt) {
            (Some(Key::ArrowUp), false) => self.step(-1),
            (Some(Key::ArrowDown), false) => self.step(1),
            (Some(Key::Home), false) => self.select_at(0),
            (Some(Key::End), false) => self.select_at(self.order.len().saturating_sub(1)),
            (Some(Key::ArrowUp), true) => self.on_selected(cx, |ops, id| ops.move_waiting(id, Step::Previous)),
            (Some(Key::ArrowDown), true) => self.on_selected(cx, |ops, id| ops.move_waiting(id, Step::Next)),
            (Some(Key::Space), false) => self.on_selected(cx, Operations::toggle_pause),
            (Some(Key::Delete), false) => self.on_selected(cx, Operations::cancel),
            (Some(Key::Enter), false) => self.on_selected(cx, Operations::start_now),
            _ => false,
        };
        if handled {
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn step(&mut self, by: isize) -> bool {
        let at = self.selected.and_then(|id| self.order.iter().position(|slot| slot.job == id));
        let next = match at {
            Some(at) => at.saturating_add_signed(by).min(self.order.len().saturating_sub(1)),
            None => 0,
        };
        self.select_at(next)
    }

    fn select_at(&mut self, at: usize) -> bool {
        let Some(&slot) = self.order.get(at) else { return false };
        self.selected = Some(slot.job);
        self.scroll.scroll_to_item(slot.child);
        true
    }

    /// Runs `f` on the selected job (a live one; records of finished jobs ignore it).
    fn on_selected(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut Operations, JobId)) -> bool {
        let Some(id) = self.selected else { return false };
        let live = Operations::get(cx).tasks().iter().any(|t| t.id() == id && !t.is_finished());
        if live {
            cx.update_global::<Operations, _>(|ops, _| f(ops, id));
        }
        live
    }

    /// The bar on top: what is going on, and the buttons that act on every job.
    fn bar(&self, p: &Palette, cx: &App) -> impl IntoElement {
        let ops = Operations::get(cx);
        let summary = div().flex_1().min_w_0().truncate().text_color(p.text_secondary).child(ops.tasks().summary());
        let all_paused = ops.tasks().any_pausable() && ops.tasks().all_paused();
        let pause_label = if all_paused { t("ops.resume_all") } else { t("ops.pause_all") };
        let finished = ops.tasks().iter().any(Task::is_finished) || !ops.history().is_empty();
        let active = ops.tasks().active_count() > 0;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(m::JOBS_PAD))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.divider)
            .child(summary)
            .child(super::row::bar_button(
                "jobs-pause-all",
                pause_label,
                ops.tasks().any_pausable(),
                p,
                Operations::pause_or_resume_all,
            ))
            .child(super::row::bar_button("jobs-cancel-all", t("ops.cancel_all"), active, p, Operations::cancel_all))
            .child(super::row::bar_button(
                "jobs-clear",
                t("jobs.remove_finished"),
                finished,
                p,
                Operations::clear_finished,
            ))
    }
}

impl Focusable for JobsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for JobsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let reduced = SettingsStore::read(cx).appearance.reduce_motion == filemar_core::settings::ReduceMotion::On;
        let focused = self.focus.is_focused(window);
        let ops = Operations::get(cx);
        let (live, done): (Vec<&Task>, Vec<&Task>) = ops.tasks().iter().partition(|t| !t.is_finished());
        let mut children = Vec::with_capacity(ops.tasks().iter().len() + ops.history().len() + 2);
        self.order.clear();
        let view = cx.entity();
        let select: super::row::Select =
            std::rc::Rc::new(move |id, window, cx| view.update(cx, |v, cx| v.press(id, window, cx)));
        let ctx =
            super::row::RowCtx { p, reduced, focused, selected: self.selected, selection: &self.selection, select };
        if !live.is_empty() {
            children.push(super::row::section(t("jobs.running_waiting"), p).into_any_element());
        }
        for task in live {
            self.order.push(RowSlot { job: task.id(), child: children.len() });
            children.push(super::row::task_row(task, &ctx, cx));
        }
        if !done.is_empty() || !ops.history().is_empty() {
            children.push(super::row::section(t("jobs.finished"), p).into_any_element());
        }
        // Newest first, like the records after them.
        let mut done = done;
        done.sort_by_key(|t| std::cmp::Reverse(t.progress().finished_at()));
        for task in done {
            self.order.push(RowSlot { job: task.id(), child: children.len() });
            children.push(super::row::task_row(task, &ctx, cx));
        }
        for record in ops.history().iter() {
            self.order.push(RowSlot { job: record.id, child: children.len() });
            children.push(super::row::record_row(record, &ctx));
        }
        let empty = children.is_empty();
        let list = div()
            .id("jobs-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(m::JOBS_PAD))
            .pb(px(m::JOBS_PAD))
            .children(children)
            .when(empty, |d| {
                d.flex().items_center().justify_center().text_color(p.text_secondary).child(t("ops.no_file_operations"))
            });
        div()
            .id("jobs-view")
            .track_focus(&self.focus)
            .key_context(crate::widgets::KeyContext::JobsView.as_str())
            .on_key_down(cx.listener(Self::key_down))
            .size_full()
            .flex()
            .flex_col()
            .surface(Role::Panel(Ground::Content), p)
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .child(self.bar(p, cx))
            .child(list)
    }
}
