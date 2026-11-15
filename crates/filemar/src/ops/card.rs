//! One operation in the panel: title, source/target, progress bar, state and numbers, the current item, a pending
//! conflict (both files side by side, decided right here, [`super::conflict`]) and the errors (copyable). With several
//! operations a card collapses to one line (title, small progress bar and percentage, or how it ended) and expands
//! again, its height animated; finished cards without errors collapse by themselves.

use super::task::Task;
use super::{Operations, progress};
use crate::anim::Anim;
use crate::glyphs::{self, Glyph};
use crate::list::format;
use crate::theme::{Palette, metrics as m};
use crate::widgets::selectable::{self, Selectable};
use crate::widgets::{Tooltip, button, flat_button};
use filemar_core::file_ops::Phase;
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    AnyElement, App, BorrowAppContext as _, ClipboardItem, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Rgba, StatefulInteractiveElement as _, Styled as _, canvas, div, prelude::FluentBuilder as _,
    px,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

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

/// The open state of a card (0 = one line, 1 = everything) as it animates, and the height of everything below its
/// header, measured while painting (the height the animation grows to).
pub struct CardAnim {
    open: Anim,
    natural: Rc<Cell<f32>>,
}

/// The cards' animations by task id (kept by the window; the panel is drawn from a shared reference).
pub type CardAnims = RefCell<HashMap<u64, CardAnim>>;

/// Before the first measurement a card is assumed this tall below its header.
const ESTIMATED_BODY: f32 = 72.0;

/// What every card of the panel needs.
pub struct CardCtx<'a> {
    pub p: &'a Palette,
    pub reduced: bool,
    /// Error texts can be selected through it.
    pub selection: &'a Entity<Selectable>,
    /// Several operations: cards can collapse to one line.
    pub collapsible: bool,
    pub anims: &'a CardAnims,
    /// [`anim::now`] and the collapse duration (0 with reduced motion).
    pub now: f64,
    pub duration: f32,
}

/// The card of one operation; the flag says whether it is still animating (the panel asks for frames).
pub fn card(task: &Task, ctx: &CardCtx, cx: &App) -> (AnyElement, bool) {
    let (id, p) = (task.id, ctx.p);
    let collapsed = ctx.collapsible && task.is_collapsed();
    let (open, moving, natural) = {
        let mut anims = ctx.anims.borrow_mut();
        let target = if collapsed { 0.0 } else { 1.0 };
        let a = anims.entry(id).or_insert_with(|| CardAnim { open: Anim::new(target), natural: Rc::default() });
        a.open.set(target, ctx.now, ctx.duration);
        (a.open.get(ctx.now, ctx.duration), a.open.is_moving(ctx.now, ctx.duration), a.natural.clone())
    };
    let title = div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(task.title().to_owned());
    let mut header = div().flex().items_center().gap(px(8.0));
    if ctx.collapsible {
        let glyph = glyphs::glyph(if collapsed { Glyph::Right } else { Glyph::Down }, 12.0, p.text_secondary);
        let tip = if collapsed { t("Show details") } else { t("Hide details") };
        // The chevron and the title toggle the card (a pending conflict keeps it open).
        let toggle = div()
            .id(("op-toggle", id))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .tooltip(Tooltip::text(tip))
            .on_click(move |_, _, cx| with_task(id, cx, |t| t.collapsed = Some(!t.is_collapsed())))
            .child(glyph)
            .child(title);
        header = header.child(toggle);
    } else {
        header = header.child(title);
    }
    header = if collapsed { header.children(compact(task, p, ctx.reduced)) } else { header.children(buttons(task, p)) };
    let mut card = div()
        .flex()
        .flex_col()
        .p(px(12.0))
        .rounded(px(m::RADIUS_OVERLAY as f32))
        .bg(p.content)
        .border_1()
        .border_color(p.divider)
        .child(header);
    if open > 0.0 || moving {
        let body = body(task, ctx, natural.clone(), cx);
        card = if moving {
            // Growing or shrinking: the body is clipped to the animated share of its measured height.
            let full = if natural.get() > 0.0 { natural.get() } else { ESTIMATED_BODY };
            card.child(div().flex_none().overflow_hidden().h(px(full * open)).child(body))
        } else {
            card.child(body)
        };
    }
    (card.into_any_element(), moving)
}

/// Everything below the header; measures its own height into `natural` while painting.
fn body(task: &Task, ctx: &CardCtx, natural: Rc<Cell<f32>>, cx: &App) -> gpui::Div {
    let (id, p) = (task.id, ctx.p);
    let measure = canvas(move |bounds, _, _| natural.set(f32::from(bounds.size.height)), |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full();
    let mut body = div()
        .relative()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .pt(px(4.0))
        .child(measure)
        .child(small(task.detail.clone(), p.text_secondary));
    if !task.is_finished() {
        let indeterminate = task.snapshot.phase == Phase::Scanning;
        body = body.child(div().py(px(4.0)).child(progress::bar(&task.glide, indeterminate, 4.0, p, ctx.reduced)));
    }
    body = body.child(state_line(task, p));
    if !task.is_finished() && !task.snapshot.current.as_os_str().is_empty() {
        body = body.child(small(task.snapshot.current.to_string_lossy().into_owned(), p.text_tertiary));
    }
    if let Some(pending) = &task.conflict {
        body = body.child(super::conflict::view(id, pending, p));
    }
    if task.error_count() > 0 {
        body = body.child(errors(task, p, ctx.selection, cx));
    }
    body
}

/// The one-line state of a collapsed card: a small progress bar with the percentage while it runs, else how it
/// ended.
fn compact(task: &Task, p: &Palette, reduced: bool) -> Vec<AnyElement> {
    if task.is_finished() {
        let (state, color) = final_state(task, p);
        return vec![div().flex_none().text_color(color).child(state).into_any_element()];
    }
    let indeterminate = task.snapshot.phase == Phase::Scanning;
    let bar = div().flex_none().w(px(m::OPS_MINI_BAR_WIDTH)).child(progress::bar(
        &task.glide,
        indeterminate,
        4.0,
        p,
        reduced,
    ));
    let percent = div()
        .flex_none()
        .min_w(px(36.0))
        .text_size(px(m::FONT_SMALL))
        .text_color(p.text_secondary)
        .child(format!("{} %", (task.fraction() * 100.0).floor() as u32));
    vec![bar.into_any_element(), percent.into_any_element()]
}

/// How a finished operation ended, in words and color.
fn final_state(task: &Task, p: &Palette) -> (&'static str, Rgba) {
    match task.outcome.as_ref().map(|o| (o.cancelled, o.errors.len())) {
        Some((true, _)) => (t("Cancelled"), p.text_secondary),
        Some((false, 0)) | None => (t("Done"), success(p)),
        Some((false, _)) => (t("Done with errors"), error(p)),
    }
}

fn small(text: String, color: Rgba) -> gpui::Div {
    div().truncate().text_size(px(m::FONT_SMALL)).text_color(color).child(text)
}

fn buttons(task: &Task, p: &Palette) -> Vec<AnyElement> {
    let id = task.id;
    if task.is_finished() {
        let remove = button(("op-remove", id), t("Remove"), p)
            .passive()
            .tooltip(Tooltip::text(t("Remove from the list")))
            .on_click(move |_, _, cx| cx.update_global::<Operations, _>(|ops, _| ops.remove(id)));
        return vec![remove.into_any_element()];
    }
    let paused = task.is_paused();
    let pause = button(("op-pause", id), if paused { t("Resume") } else { t("Pause") }, p).passive();
    let pause = if task.conflict.is_some() {
        pause.opacity(0.5).into_any_element()
    } else {
        pause.on_click(move |_, _, cx| with_task(id, cx, Task::toggle_pause)).into_any_element()
    };
    let cancel = button(("op-cancel", id), t("Cancel"), p)
        .passive()
        .tooltip(Tooltip::text(t("Stop this operation; what is done stays done")))
        .on_click(move |_, _, cx| with_task(id, cx, Task::cancel));
    vec![pause, cancel.into_any_element()]
}

/// "Copying · 1.2 GB of 3.4 GB · 120 of 300 items · 45 MB/s · 1 min left", or the final state.
fn state_line(task: &Task, p: &Palette) -> impl IntoElement {
    let s = &task.snapshot;
    let (state, color) = if task.is_finished() {
        final_state(task, p)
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
        let mut total = String::new();
        format::size_human(s.done_bytes.min(s.total_bytes), &mut a);
        format::size_human(s.total_bytes, &mut total);
        text.push_str(&tf!("{} of {}", a, total));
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
    // The text is put together on the click, not copied into the button on every frame.
    let copy = button(("op-copy", id), t("Copy"), p)
        .passive()
        .tooltip(Tooltip::text(t("Copy the errors to the clipboard")))
        .on_click(move |_, _, cx| {
            let text = cx
                .global::<Operations>()
                .tasks
                .iter()
                .find(|t| t.id == id)
                .map(|task| format!("{}\n{}", task.title(), task.errors_text));
            if let Some(text) = text {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        });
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
