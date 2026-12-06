//! The rows of the jobs view: a job's icon, id and title over its state line, the buttons that fit its state, and
//! under them its progress bar, a pending conflict or its failed items – the pieces of an operation's card
//! (`ops::card`), laid out as a list. Records of finished jobs show how they ended and when.

use crate::ops::card::ErrorsOf;
use crate::ops::card::{self, size};
use crate::ops::history::{Ending, JobRecord};
use crate::ops::look::{self, Icon};
use crate::ops::{Operations, Task, progress};
use crate::widgets::Tooltip;
use crate::widgets::selectable::Selectable;
use filemar_core::step::Step;
use filemar_fs::time::Timestamp;
use filemar_fs::transfer::JobId;
use filemar_i18n::t;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, App, BorrowAppContext as _, ClipboardItem, Div, Entity, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// What a press on a row does: select job `id` and give the view the focus.
pub(super) type Select = Rc<dyn Fn(JobId, &mut Window, &mut App)>;

/// What every row needs.
pub(super) struct RowCtx<'a> {
    pub(crate) p: &'static Palette,
    pub(crate) reduced: bool,
    /// The view has the keyboard focus (the selection is drawn in the accent color).
    pub(crate) focused: bool,
    pub(crate) selected: Option<JobId>,
    pub(crate) selection: &'a Entity<Selectable<ErrorsOf>>,
    /// A press on a row: select its job and give the view the focus.
    pub(crate) select: Select,
}

/// A section label ("Running and waiting", "Finished").
pub(super) fn section(label: &str, p: &Palette) -> Div {
    div()
        .pt(px(14.0))
        .pb(px(4.0))
        .px(px(12.0))
        .text_size(px(m::FONT_SMALL))
        .text_color(p.text_secondary)
        .child(label.to_owned())
}

/// A button of the bar on top; `f` acts on the operation list.
pub(super) fn bar_button(
    id: &'static str,
    label: &str,
    enabled: bool,
    p: &Palette,
    f: fn(&mut Operations),
) -> AnyElement {
    let button = look::button(id, label.to_owned(), false, p);
    if enabled {
        button.on_click(move |_, _, cx| cx.update_global::<Operations, _>(|ops, _| f(ops))).into_any_element()
    } else {
        button.opacity(0.45).into_any_element()
    }
}

/// The row's frame: the selection's fill, hover, and a press that selects it and gives the view the focus.
fn frame(id: JobId, ctx: &RowCtx) -> Stateful<Div> {
    let p = ctx.p;
    let selected = ctx.selected == Some(id);
    let fill = match (selected, ctx.focused) {
        (true, true) => Some(mix(p.content, p.accent, 0.18)),
        (true, false) => Some(mix(p.content, p.text, 0.08)),
        (false, _) => None,
    };
    let hover = mix(p.content, p.text, 0.05);
    let select = ctx.select.clone();
    div()
        .id(("job", id.get()))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .when_some(fill, |d, fill| d.bg(fill))
        .when(fill.is_none(), |d| d.hover(move |s| s.bg(hover)))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| select(id, window, cx))
}

/// "#12  Copying 3 items to “Backup”", with where it works as the tooltip.
fn title(id: JobId, text: &str, detail: &str, p: &Palette) -> Stateful<Div> {
    div()
        .id(("job-title", id.get()))
        .flex()
        .gap(px(8.0))
        .min_w_0()
        .child(div().flex_none().text_color(p.text_tertiary).child(format!("#{id}")))
        .child(div().min_w_0().truncate().child(text.to_owned()))
        .when(!detail.is_empty(), |d| d.tooltip(Tooltip::text(detail.to_owned())))
}

/// The row of an operation in the operation list (running, waiting or finished with its card still around).
pub(super) fn task_row(task: &Task, ctx: &RowCtx, cx: &App) -> AnyElement {
    let (id, p) = (task.id(), ctx.p);
    let (finished, errors, cancelled) = (task.is_finished(), task.error_count(), task.is_cancelled());
    let (icon, icon_color) = match () {
        _ if !finished || cancelled => (task.text().icon, p.text_secondary),
        _ if errors > 0 => (Icon::Warning, Tone::Warning.color(p)),
        _ => (Icon::Done, p.accent),
    };
    let text = if cancelled { &task.text().running } else { task.title() };
    let header = look::header(
        look::icon_cell(icon, icon_color),
        title(id, text, &task.text().detail, p),
        card::sub_line(task, p, cx),
    )
    .children(buttons(task, p, cx));
    let mut row = frame(id, ctx).child(header);
    if !finished && task.conflicts().pending().is_none() && !task.is_waiting() {
        let fill = if task.is_paused() { p.text_tertiary } else { p.accent };
        let progress = task.progress();
        let bar = progress::bar_in(progress.glide(), progress.snapshot().indeterminate(), 4.0, fill, p, ctx.reduced);
        row = row.child(look::indented().child(bar));
    }
    if let Some(pending) = task.conflicts().pending() {
        row = row.child(look::indented().child(crate::ops::conflict::view(id, pending, p)));
    }
    if errors > 0 && task.card().errors_open() {
        row = row.child(look::indented().child(card::error_list(task, p, ctx.selection, cx)));
    }
    row.into_any_element()
}

/// Move up / down and Start now while it waits, Pause / Resume and Cancel until it ends.
/// A button of a job's row; with the job it makes the button's element id.
#[derive(Clone, Copy)]
enum JobButton {
    MoveUp,
    MoveDown,
    StartNow,
    Pause,
    Resume,
    Cancel,
}

impl JobButton {
    fn id(self, job: JobId) -> gpui::ElementId {
        let name = match self {
            JobButton::MoveUp => "job-move-up",
            JobButton::MoveDown => "job-move-down",
            JobButton::StartNow => "job-start-now",
            JobButton::Pause => "job-pause",
            JobButton::Resume => "job-resume",
            JobButton::Cancel => "job-cancel",
        };
        (name, job.get()).into()
    }
}

fn buttons(task: &Task, p: &Palette, cx: &App) -> Vec<AnyElement> {
    let id = task.id();
    let mut out = Vec::with_capacity(5);
    if task.is_finished() {
        return out;
    }
    let act = move |f: fn(&mut Operations, JobId)| {
        move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut App| {
            cx.update_global::<Operations, _>(|ops, _| f(ops, id));
        }
    };
    if task.is_waiting() {
        let ops = Operations::get(cx);
        let moves = [
            (Step::Previous, JobButton::MoveUp, Icon::FoldOut, t("jobs.move_up")),
            (Step::Next, JobButton::MoveDown, Icon::FoldIn, t("jobs.move_down")),
        ];
        for (step, which, icon, tip) in moves {
            let button = look::icon_button(which.id(id), icon, p).tooltip(Tooltip::text(tip));
            let button = if ops.tasks().can_move_waiting(id, step) {
                button
                    .on_click(move |_, _, cx: &mut App| {
                        cx.update_global::<Operations, _>(|ops, _| ops.move_waiting(id, step));
                    })
                    .into_any_element()
            } else {
                button.opacity(0.35).into_any_element()
            };
            out.push(button);
        }
        let now = look::button(JobButton::StartNow.id(id), t("ops.start_now"), false, p)
            .tooltip(Tooltip::text(t("ops.start_now_tip")))
            .on_click(act(Operations::start_now));
        out.push(now.into_any_element());
    }
    if task.conflicts().pending().is_none() {
        let pause = if task.is_paused() {
            look::button(JobButton::Resume.id(id), t("ops.resume"), false, p)
                .on_click(act(Operations::toggle_pause))
                .into_any_element()
        } else {
            let tip = if task.is_waiting() { t("ops.hold_tip") } else { t("ops.pause") };
            look::icon_button(JobButton::Pause.id(id), Icon::Pause, p)
                .tooltip(Tooltip::text(tip))
                .on_click(act(Operations::toggle_pause))
                .into_any_element()
        };
        out.push(pause);
    }
    let cancel = look::button(JobButton::Cancel.id(id), t("common.cancel"), false, p)
        .tooltip(Tooltip::text(t("ops.stop_operation_what_done")))
        .on_click(act(Operations::cancel));
    out.push(cancel.into_any_element());
    out
}

/// The row of a finished operation whose card is gone.
pub(super) fn record_row(record: &JobRecord, ctx: &RowCtx) -> AnyElement {
    let (id, p) = (record.id, ctx.p);
    let (icon, color) = match record.ending {
        Ending::Done => (Icon::Done, p.accent),
        Ending::Failed(_) => (Icon::Warning, Tone::Warning.color(p)),
        Ending::Cancelled => (record.icon, p.text_secondary),
    };
    let mut line = look::sub(p).child(record_line(record));
    if let Some(compare) = &record.compare {
        line = line.child("·").child(compare.summary().clone());
        // Older records keep only the summary, not the result: no details to show.
        if compare.has_result() {
            line = line.child("·").child(card::details_link(id, p));
        }
    }
    if !record.errors.is_empty() {
        // The text (can be megabytes) is put together on the click, not copied into the link on every render.
        let copy = look::link(("job-copy-errors", id.get()), t("common.copy"), p)
            .tooltip(Tooltip::text(t("ops.copy_errors_clipboard")))
            .on_click(move |_, _, cx| {
                let history = &Operations::get(cx).history();
                let record = history.iter().find(|r| r.id == id);
                let text = record.map(|r| crate::ops::error_lines::copied(&r.title, &r.errors));
                if let Some(text) = text {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            });
        line = line.child("·").child(copy);
    }
    let header = look::header(look::icon_cell(icon, color), title(id, &record.title, &record.detail, p), line);
    frame(id, ctx).child(header).into_any_element()
}

/// "Done · 14:02 · 1.2 GB in 3 s".
fn record_line(record: &JobRecord) -> String {
    let mut when = String::new();
    filemar_ui_base::format::date_format().write(Some(record.ended), Timestamp::now(), &mut when);
    let mut parts = vec![record.ending_text(), when];
    let took = card::duration(record.took.as_secs_f64().max(1.0));
    if let Some(bytes) = record.bytes {
        parts.push(filemar_i18n::tf!("ops.in", size(bytes), took));
    } else if record.ending == Ending::Done {
        parts.push(filemar_i18n::tf!("ops.done_in", took));
    }
    parts.join(" · ")
}
