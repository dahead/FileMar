//! One operation in the panel: title, source/target, progress bar, state and numbers, the current item, a pending
//! conflict (both files side by side, decided right here, [`super::conflict`]) and the errors (copyable).

use super::task::Task;
use super::{Operations, progress};
use crate::list::format;
use crate::theme::{Palette, metrics as m};
use crate::widgets::selectable::{self, Selectable};
use crate::widgets::{Tooltip, button, flat_button};
use filemar_core::file_ops::Phase;
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    AnyElement, App, BorrowAppContext as _, ClipboardItem, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Rgba, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};
use std::fmt::Write as _;

/// Error lines shown in a card (all of them are copied).
const MAX_ERROR_LINES: usize = 200;

/// Fluent "success" foreground for light and dark surfaces.
pub fn success(p: &Palette) -> Rgba {
    crate::theme::palettes::c(if p.dark { 0x6CCB5F } else { 0x0F7B0F })
}

/// Fluent "critical" foreground.
pub fn error(p: &Palette) -> Rgba {
    crate::theme::palettes::c(if p.dark { 0xFF99A4 } else { 0xC42B1C })
}

/// Fluent "caution" foreground.
pub fn warn(p: &Palette) -> Rgba {
    crate::theme::palettes::c(if p.dark { 0xFCE100 } else { 0x9D5D00 })
}

/// Runs `f` on task `id` of the global (a button of its card was pressed).
pub(super) fn with_task(id: u64, cx: &mut App, f: impl FnOnce(&mut Task)) {
    cx.update_global::<Operations, _>(|ops, _| {
        if let Some(task) = ops.task_mut(id) {
            f(task);
        }
    });
}

/// The card of one operation; error texts can be selected through `selection`.
pub fn card(task: &Task, p: &Palette, reduced: bool, selection: &Entity<Selectable>, cx: &App) -> AnyElement {
    let id = task.id;
    let title = div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(task.title().to_owned());
    let header = div().flex().items_center().gap(px(8.0)).child(title).children(buttons(task, p));
    let mut card = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(12.0))
        .rounded(px(m::RADIUS_OVERLAY as f32))
        .bg(p.content)
        .border_1()
        .border_color(p.divider)
        .child(header)
        .child(small(task.detail.clone(), p.text_secondary));
    if !task.is_finished() {
        let indeterminate = task.snapshot.phase == Phase::Scanning;
        card = card.child(div().py(px(4.0)).child(progress::bar(&task.glide, indeterminate, 4.0, p, reduced)));
    }
    card = card.child(state_line(task, p));
    if !task.is_finished() && !task.snapshot.current.as_os_str().is_empty() {
        card = card.child(small(task.snapshot.current.to_string_lossy().into_owned(), p.text_tertiary));
    }
    if let Some(pending) = &task.conflict {
        card = card.child(super::conflict::view(id, pending, p));
    }
    if task.error_count() > 0 {
        card = card.child(errors(task, p, selection, cx));
    }
    card.into_any_element()
}

fn small(text: String, color: Rgba) -> gpui::Div {
    div().truncate().text_size(px(m::FONT_SMALL)).text_color(color).child(text)
}

fn buttons(task: &Task, p: &Palette) -> Vec<AnyElement> {
    let id = task.id;
    if task.is_finished() {
        let remove = button(("op-remove", id), t("Remove"), p)
            .tooltip(Tooltip::text(t("Remove from the list")))
            .on_click(move |_, _, cx| cx.update_global::<Operations, _>(|ops, _| ops.remove(id)));
        return vec![remove.into_any_element()];
    }
    let paused = task.is_paused();
    let pause = button(("op-pause", id), if paused { t("Resume") } else { t("Pause") }, p);
    let pause = if task.conflict.is_some() {
        pause.opacity(0.5).into_any_element()
    } else {
        pause.on_click(move |_, _, cx| with_task(id, cx, Task::toggle_pause)).into_any_element()
    };
    let cancel = button(("op-cancel", id), t("Cancel"), p)
        .tooltip(Tooltip::text(t("Stop this operation; what is done stays done")))
        .on_click(move |_, _, cx| with_task(id, cx, Task::cancel));
    vec![pause, cancel.into_any_element()]
}

/// "Copying · 1.2 GB of 3.4 GB · 120 of 300 items · 45 MB/s · 1 min left", or the final state.
fn state_line(task: &Task, p: &Palette) -> impl IntoElement {
    let s = &task.snapshot;
    let (state, color) = if let Some(outcome) = &task.outcome {
        match (outcome.cancelled, outcome.errors.len()) {
            (true, _) => (t("Cancelled"), p.text_secondary),
            (false, 0) => (t("Done"), success(p)),
            (false, _) => (t("Done with errors"), error(p)),
        }
    } else if task.conflict.is_some() {
        (t("Waiting for your decision"), warn(p))
    } else if task.is_paused() {
        (t("Paused"), warn(p))
    } else if s.phase == Phase::Scanning {
        (t("Counting items …"), p.text_secondary)
    } else {
        ("", p.text)
    };
    let mut text = String::new();
    let mut a = String::new();
    if s.total_bytes > 0 {
        format::size_human(s.done_bytes.min(s.total_bytes), &mut a);
        text.push_str(&a);
        text.push_str(t(" of "));
        format::size_human(s.total_bytes, &mut a);
        text.push_str(&a);
    }
    if s.total_items > 0 {
        if !text.is_empty() {
            text.push_str("  ·  ");
        }
        let (mut done, mut total) = (String::new(), String::new());
        format::thousands(s.done_items.min(s.total_items), &mut done);
        format::thousands(s.total_items, &mut total);
        text.push_str(&tf!("{} of {} items", done, total));
    }
    if let Some(rate) = task.rate() {
        format::size_human(rate as u64, &mut a);
        let _ = write!(text, "  ·  {a}/s");
        let left = s.total_bytes.saturating_sub(s.done_bytes) as f64 / rate;
        if left >= 1.0 {
            text.push_str(&tf!("  ·  {} left", duration(left)));
        }
    }
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .when(!state.is_empty(), |d| d.child(div().font_weight(FontWeight::SEMIBOLD).text_color(color).child(state)))
        .child(div().flex_1().min_w_0().truncate().text_color(p.text_secondary).child(text))
}

fn duration(secs: f64) -> String {
    let secs = secs.round() as u64;
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min", secs.div_ceil(60)),
        _ => format!("{} h {} min", secs / 3600, (secs % 3600) / 60),
    }
}

fn errors(task: &Task, p: &Palette, selection: &Entity<Selectable>, cx: &App) -> impl IntoElement {
    let id = task.id;
    let label = match (task.errors_open, task.error_count()) {
        (true, _) => t("Hide errors").to_owned(),
        (false, 1) => t("Show 1 error").to_owned(),
        (false, n) => tf!("Show {} errors", n),
    };
    let toggle = flat_button(("op-errors", id), p)
        .text_color(error(p))
        .child(label)
        .on_click(move |_, _, cx| with_task(id, cx, |t| t.errors_open = !t.errors_open));
    let text = format!("{}\n{}", task.title(), task.errors_text);
    let copy = button(("op-copy", id), t("Copy"), p)
        .tooltip(Tooltip::text(t("Copy the errors to the clipboard")))
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone())));
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .pt(px(4.0))
        .child(div().flex().items_center().gap(px(8.0)).child(toggle).child(copy))
        .when(task.errors_open, |d| {
            d.child(
                div()
                    .id(("op-error-list", id))
                    .max_h(px(m::OPS_ERRORS_HEIGHT))
                    .overflow_y_scroll()
                    .p(px(8.0))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .bg(p.layer)
                    .text_size(px(m::FONT_MONO))
                    .text_color(p.text_secondary)
                    .child(selectable::label(selection, format!("op-errors-{id}"), shown_errors(task), p, cx))
                    .when(task.error_count() > MAX_ERROR_LINES, |d| {
                        d.child(div().child(tf!("… {} more (Copy shows all)", task.error_count() - MAX_ERROR_LINES)))
                    }),
            )
        })
}

/// The first [`MAX_ERROR_LINES`] lines of the errors (one selectable text).
fn shown_errors(task: &Task) -> String {
    if task.error_count() <= MAX_ERROR_LINES {
        return task.errors_text.trim_end().to_owned();
    }
    let mut out = String::new();
    for line in task.errors_text.lines().take(MAX_ERROR_LINES) {
        out.push_str(line);
        out.push('\n');
    }
    out.truncate(out.trim_end().len());
    out
}
