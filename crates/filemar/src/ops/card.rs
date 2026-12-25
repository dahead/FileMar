//! The card of one file operation at the bottom of the file list (look: [`super::look`]). While it runs: its icon,
//! the title with names only (full paths in the tooltip), one secondary line (`11,186 of 40,000 · 182 MB/s · about
//! 20 s left`), a thin bar and the current item; Pause, Cancel and ✕ (hides the card, the operation goes on). A
//! conflict is decided inside the card ([`super::conflict`]). When it ends: a check, what was done and how long it
//! took, Undo while it is the window's newest step; failed items as a warning with a list that folds out.

use super::error_lines::{self, MAX_ERROR_LINES};
use super::look::{self, Icon};
use super::queue::Waiting;
use super::task::{Ending, Task, TaskPhase};
use super::{Operations, TaskList, progress};
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::Tooltip;
use crate::widgets::selectable::{self, Selectable};
use filemar_fs::transfer::{JobId, JobKind};
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::format;
use filemar_ui_base::notice::Notice;
use filemar_ui_base::surface::{Ground, Role, Surfaced as _};
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, BorrowAppContext as _, ClipboardItem, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;
use std::time::Duration;

/// Undoes an operation (the window's Undo).
pub(crate) type Undo = Rc<dyn Fn(&mut Window, &mut App)>;

/// The selectable label of a job's failed items: one per job in the operation cards and in the jobs view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ErrorsOf(pub(crate) JobId);

/// What every card of a window needs.
pub(crate) struct CardCtx<'a> {
    pub(crate) p: &'a Palette,
    pub(crate) reduced: bool,
    /// Error texts can be selected through it.
    pub(crate) selection: &'a Entity<Selectable<ErrorsOf>>,
    /// The operation whose undo step is the newest of the window, and how to undo it.
    pub(crate) undo: Option<(JobId, Undo)>,
}

/// The card of one operation.
pub(crate) fn card(task: &Task, ctx: &CardCtx, cx: &App) -> AnyElement {
    let (id, p, phase) = (task.id(), ctx.p, task.phase());
    let title = div()
        .id(("op-title", id.get()))
        .truncate()
        .child(task.title().to_owned())
        .when(!task.text().detail.is_empty(), |d| d.tooltip(Tooltip::text(task.text().detail.clone())));
    let header = look::header(status_icon(task.text().kind, phase.ending(), p), title, sub_line(task, p, cx))
        .children(buttons(task, &phase, ctx));
    let mut card = look::card(p).child(header);
    if let Some(bar) = bar(task, &phase, p, ctx.reduced) {
        card = card.child(look::indented().child(bar));
        if let Some(name) = task.progress().snapshot().current.file_name() {
            let current = div().truncate().text_size(px(m::FONT_SMALL)).text_color(p.text_tertiary);
            card = card.child(look::indented().child(current.child(name.to_string_lossy().into_owned())));
        }
    }
    card.children(below(task, &phase, p, ctx.selection, cx)).into_any_element()
}

/// The icon of a job of `kind`: a check when it is done, a warning when items failed.
pub(crate) fn status_icon(kind: JobKind, ending: Option<Ending>, p: &Palette) -> gpui::Div {
    let (icon, color) = match ending {
        Some(Ending::Done) => (Icon::Done, p.accent),
        Some(Ending::Failed(_)) => (Icon::Warning, Tone::Warning.color(p)),
        Some(Ending::Cancelled) | None => (Icon::of_job(kind), p.text_secondary),
    };
    look::icon_cell(icon, color)
}

/// The progress bar while the job's worker runs and asks nothing.
pub(crate) fn bar(task: &Task, phase: &TaskPhase, p: &Palette, reduced: bool) -> Option<gpui::Div> {
    let fill = match phase {
        TaskPhase::Running => p.accent,
        TaskPhase::Paused => p.text_tertiary,
        TaskPhase::Waiting { .. } | TaskPhase::Asking(_) | TaskPhase::Finished(_) => return None,
    };
    let progress = task.progress();
    Some(progress::bar_in(progress.glide(), progress.snapshot().indeterminate(), 4.0, fill, p, reduced))
}

/// What goes under a job's header: the pending conflict, or the failed items when their list is open.
pub(crate) fn below(
    task: &Task,
    phase: &TaskPhase,
    p: &Palette,
    selection: &Entity<Selectable<ErrorsOf>>,
    cx: &App,
) -> Option<gpui::Div> {
    match phase {
        TaskPhase::Asking(pending) => Some(look::indented().child(super::conflict::view(task.id(), pending, p))),
        _ if task.error_count() > 0 && task.card().errors_open() => {
            Some(look::indented().child(error_list(task, p, selection, cx)))
        }
        _ => None,
    }
}

/// Pause / Resume, Cancel and ✕ while it runs; Undo and ✕ when it is done.
fn buttons(task: &Task, phase: &TaskPhase, ctx: &CardCtx) -> Vec<AnyElement> {
    let (id, p) = (task.id(), ctx.p);
    let mut out = Vec::with_capacity(3);
    if let TaskPhase::Finished(ending) = phase {
        let undo = ctx.undo.as_ref().filter(|(of, _)| *of == id && *ending == Ending::Done);
        if let Some((_, undo)) = undo {
            let undo = undo.clone();
            let button = look::button(("op-undo", id.get()), t("common.undo"), false, p)
                .tooltip(Tooltip::text(t("ops.undo_operation")))
                .on_click(move |_, window, cx| undo(window, cx));
            out.push(button.into_any_element());
        }
        let remove = look::icon_button(("op-remove", id.get()), Icon::Close, p)
            .tooltip(Tooltip::text(t("ops.remove_list")))
            .on_click(move |_, _, cx| cx.update_global::<Operations, _>(|ops, _| ops.hide(id)));
        out.push(remove.into_any_element());
        return out;
    }
    if let TaskPhase::Waiting { .. } = phase {
        let now = look::button(("op-start-now", id.get()), t("ops.start_now"), false, p)
            .tooltip(Tooltip::text(t("ops.start_now_tip")))
            .on_click(move |_, _, cx| cx.update_global::<Operations, _>(|ops, _| ops.start_now(id)));
        out.push(now.into_any_element());
    }
    let toggle = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
        cx.update_global::<Operations, _>(|ops, _| ops.toggle_pause(id));
    };
    let pause = match phase {
        TaskPhase::Paused | TaskPhase::Waiting { held: true } => {
            Some(look::button(("op-resume", id.get()), t("ops.resume"), false, p).on_click(toggle).into_any_element())
        }
        TaskPhase::Running | TaskPhase::Waiting { held: false } => {
            let tip = if let TaskPhase::Waiting { .. } = phase { t("ops.hold_tip") } else { t("ops.pause") };
            let button = look::icon_button(("op-pause", id.get()), Icon::Pause, p);
            Some(button.tooltip(Tooltip::text(tip)).on_click(toggle).into_any_element())
        }
        TaskPhase::Asking(_) | TaskPhase::Finished(_) => None,
    };
    out.extend(pause);
    let cancel = look::button(("op-cancel", id.get()), t("common.cancel"), false, p)
        .tooltip(Tooltip::text(t("ops.stop_operation_what_done")))
        .on_click(move |_, _, cx| cx.update_global::<Operations, _>(|ops, _| ops.cancel(id)));
    let hide = look::icon_button(("op-hide", id.get()), Icon::Close, p)
        .tooltip(Tooltip::text(t("ops.hide_operation_goes")))
        .on_click(move |_, _, cx| {
            cx.update_global::<Operations, _>(|ops, _| ops.hide(id));
            notice_hidden(1, cx);
        });
    out.push(cancel.into_any_element());
    out.push(hide.into_any_element());
    out
}

/// After ✕ on cards of `running` operations that still run: a short notice in the status bar that they go on in the
/// background and how to cancel them (without the status bar: through Edit › Show file operations).
pub(crate) fn notice_hidden(running: usize, cx: &App) {
    let status_bar = SettingsStore::read(cx).layout.show_status_bar;
    let text = match (running, status_bar) {
        (0, _) => return,
        (1, true) => t("ops.hidden_goes_on_status"),
        (1, false) => t("ops.hidden_goes_on_menu"),
        (_, true) => t("ops.hidden_go_on_status"),
        (_, false) => t("ops.hidden_go_on_menu"),
    };
    filemar_ui_base::notice::post(Notice::info(text));
}

/// The secondary line: progress in numbers, the waiting decision, its place in the queue, or how it ended.
pub(crate) fn sub_line(task: &Task, p: &Palette, cx: &App) -> gpui::Div {
    let (id, s) = (task.id(), task.progress().snapshot());
    let line = look::sub(p);
    if let Some(result) = task.compare_result() {
        return compare_line(task, result, line, p);
    }
    match task.phase() {
        TaskPhase::Finished(Ending::Cancelled) => {
            let counts = counts(task, false);
            let text = if counts.is_empty() {
                t("common.cancelled").to_owned()
            } else {
                format!("{} · {counts}", t("common.cancelled"))
            };
            line.child(text)
        }
        TaskPhase::Finished(Ending::Done) => {
            let took = format::duration_text(task.progress().elapsed().max(Duration::from_secs(1)));
            let text =
                if s.done_bytes > 0 { tf!("ops.in", size(s.done_bytes), took) } else { tf!("ops.done_in", took) };
            line.child(text)
        }
        TaskPhase::Finished(Ending::Failed(errors)) => {
            let failed = filemar_i18n::tn!("ops.items_failed", errors);
            let list = if task.card().errors_open() { t("ops.hide_list") } else { t("ops.show_list") };
            let toggle = look::link(("op-errors", id.get()), list, p)
                .on_click(move |_, _, cx| super::with_task(id, cx, |t| t.card_mut().toggle_errors()));
            // The text is put together on the click, not copied into the link on every frame.
            let copy = look::link(("op-copy", id.get()), t("common.copy"), p)
                .tooltip(Tooltip::text(t("ops.copy_errors_clipboard")))
                .on_click(move |_, _, cx| {
                    let text = Operations::get(cx)
                        .tasks()
                        .find(id)
                        .and_then(|task| task.ended().map(|e| error_lines::copied(task.title(), &e.outcome.errors)));
                    if let Some(text) = text {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                });
            line.child(failed).child("·").child(toggle).child("·").child(copy)
        }
        TaskPhase::Asking(_) => line.child(look::dot(Tone::Warning.color(p))).child(t("ops.waiting_decision")),
        TaskPhase::Waiting { .. } => line.child(waiting_text(task, cx)),
        // A search counts what it found, it has nothing to count ahead.
        TaskPhase::Running if task.text().kind.finds() => line.child(found(s)),
        TaskPhase::Paused if task.text().kind.finds() => line.child(format!("{} · {}", t("ops.paused"), found(s))),
        TaskPhase::Running | TaskPhase::Paused if s.indeterminate() => line.child(t("ops.counting_items")),
        TaskPhase::Paused => line.child(format!("{} · {}", t("ops.paused"), counts(task, true))),
        TaskPhase::Running => {
            let rate = task.progress().rate();
            let mut text = counts(task, rate.is_none());
            if let Some(rate) = rate {
                text.push_str(" · ");
                text.push_str(&rate.text());
                if let Some(left) = time_left(task) {
                    text.push_str(" · ");
                    text.push_str(&tf!("ops.about_left", format::duration_text(left)));
                }
            }
            line.child(text)
        }
    }
}

/// A finished comparison: its answer and "Details…" (the result as a tab), then failed files like other jobs.
fn compare_line(task: &Task, result: &filemar_fs::compare::CompareResult, line: gpui::Div, p: &Palette) -> gpui::Div {
    let id = task.id();
    let mut line = line.child(crate::compared::summary(result)).child("·").child(details_link(id, p));
    if !result.errors.is_empty() {
        let list = if task.card().errors_open() { t("ops.hide_list") } else { t("ops.show_list") };
        let toggle = look::link(("op-errors", id.get()), list, p)
            .on_click(move |_, _, cx| super::with_task(id, cx, |t| t.card_mut().toggle_errors()));
        line =
            line.child("·").child(filemar_i18n::tn!("ops.items_failed", result.errors.len())).child("·").child(toggle);
    }
    line
}

/// What "Details…" of a finished comparison does: the window layer shows the result as a tab of the window the
/// link is in. Installed once at the start ([`on_details`]).
struct ShowDetails(fn(JobId, &mut Window, &mut App));

impl gpui::Global for ShowDetails {}

/// Installs what "Details…" does with comparison `id` (once, at the start).
pub(crate) fn on_details(show: fn(JobId, &mut Window, &mut App), cx: &mut App) {
    cx.set_global(ShowDetails(show));
}

/// "Details…": the result of comparison `id` as a tab of the window the link is in.
pub(crate) fn details_link(id: JobId, p: &Palette) -> gpui::Stateful<gpui::Div> {
    look::link(("op-details", id.get()), t("compare.details"), p)
        .tooltip(Tooltip::text(t("compare.details_tip")))
        .on_click(move |_, window, cx| {
            if let Some(show) = cx.try_global::<ShowDetails>().map(|s| s.0) {
                show(id, window, cx);
            }
        })
}

/// "Waiting for “Copying 3 items to …”", "Held".
pub(crate) fn waiting_text(task: &Task, cx: &App) -> String {
    match task.waiting().and_then(Waiting::waits_for) {
        _ if task.phase().is_paused() => t("ops.held").to_owned(),
        Some(behind) => match Operations::get(cx).tasks().find(behind) {
            Some(other) => tf!("ops.waiting_for", other.title()),
            None => t("ops.waiting").to_owned(),
        },
        None => t("ops.waiting").to_owned(),
    }
}

/// "120 results": what a search found so far.
pub(crate) fn found(s: &filemar_fs::transfer::ProgressSnapshot) -> String {
    let mut text = String::new();
    format::thousands(s.done_items, &mut text);
    filemar_i18n::tn!("find.results", s.done_items, text)
}

/// "11,186 of 40,000", with `bytes` also " · 1.1 GB of 2.4 GB".
fn counts(task: &Task, bytes: bool) -> String {
    let s = task.progress().snapshot();
    let mut parts: Vec<String> = Vec::with_capacity(2);
    if s.total_items > 0 {
        parts.push(tf!("common.x_of_y", number(s.done_items.min(s.total_items)), number(s.total_items)));
    }
    if bytes && s.total_bytes > 0 {
        parts.push(tf!("common.x_of_y", size(s.done_bytes.min(s.total_bytes)), size(s.total_bytes)));
    }
    parts.join(" · ")
}

/// The time left at the current rate while it runs, once the rate is known and the totals are counted.
pub(crate) fn time_left(task: &Task) -> Option<Duration> {
    if !matches!(task.phase(), TaskPhase::Running) {
        return None;
    }
    let s = task.progress().snapshot();
    let left = task.progress().rate()?.time_for(s.total_bytes.saturating_sub(s.done_bytes));
    (left >= Duration::from_secs(1) && !s.counting).then_some(left)
}

/// The summary card's line: `41 % · 1 waits for a decision · about 1 min left`.
pub(crate) fn summary_line(ops: &TaskList) -> String {
    let mut parts = vec![format::percent_text(ops.fraction())];
    match ops.iter().filter(|t| t.conflicts().pending().is_some()).count() {
        0 => {}
        n => parts.push(filemar_i18n::tn!("ops.wait_decision", n)),
    }
    // Operations run side by side: the slowest decides.
    if let Some(left) = ops.running().filter_map(time_left).max() {
        parts.push(tf!("ops.about_left", format::duration_text(left)));
    }
    if ops.running().next().is_none() {
        parts.clear();
        parts.push(ops.summary());
    }
    parts.join(" · ")
}

/// The failed items, "name · reason" per line (selectable; Copy takes them all with full paths).
pub(crate) fn error_list(
    task: &Task,
    p: &Palette,
    selection: &Entity<Selectable<ErrorsOf>>,
    cx: &App,
) -> impl IntoElement {
    let id = task.id();
    let shown = task.ended().map(|e| error_lines::shown(&e.outcome.errors)).unwrap_or_default();
    div()
        .id(("op-error-list", id.get()))
        .max_h(px(m::OPS_ERRORS_HEIGHT))
        .overflow_y_scroll()
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(6.0))
        .surface(Role::Panel(Ground::Content), p)
        .text_size(px(m::FONT_SMALL))
        .child(selectable::label(selection, ErrorsOf(id), shown, p, cx))
        .when(task.error_count() > MAX_ERROR_LINES, |d| {
            let more = tf!("ops.more_copy_shows_all", task.error_count() - MAX_ERROR_LINES);
            d.child(div().text_color(p.text_secondary).child(more))
        })
}

pub(crate) fn size(bytes: u64) -> String {
    let mut out = String::new();
    format::size_human(bytes, &mut out);
    out
}

fn number(n: u64) -> String {
    let mut out = String::new();
    format::thousands(n, &mut out);
    out
}
