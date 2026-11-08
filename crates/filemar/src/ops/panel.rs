//! The "File operations" panel: a floating card inside the app window (above the file list, at the bottom right)
//! with the overall progress at the top and one card per operation below, newest first. Closing it never stops
//! anything; it opens again from the status bar, Edit → Show file operations, by itself after 1.5 s, or for a
//! conflict. The window owns the open state ([`panel`] gets a close callback).

use super::{Operations, card, progress};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::selectable::Selectable;
use crate::widgets::{Tooltip, button, flat_button};
use filemar_core::i18n::t;
use gpui::{
    AnyElement, App, BorrowAppContext as _, ClipboardItem, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

/// The panel for one window; `close` hides it there.
pub fn panel(
    p: &'static Palette,
    reduced: bool,
    selection: &Entity<Selectable>,
    close: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let ops = Operations::get(cx);
    // As tall as its cards need, up to the space above the status bar (a conflict shows its buttons at once).
    let free = f32::from(window.viewport_size().height) - m::TITLE_BAR_HEIGHT - m::STATUS_BAR_HEIGHT - 24.0;
    let max_height = free.max(160.0);
    let title_row = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(t("File operations")))
        .child(
            flat_button("ops-close", p)
                .tooltip(Tooltip::text(t("Close (the operations keep running)")))
                .child("✕")
                .on_click(move |_, window, cx| close(window, cx)),
        );
    let mut cards =
        div().id("ops-cards").flex().flex_col().gap(px(8.0)).p(px(12.0)).overflow_y_scroll().flex_1().min_h_0();
    if ops.tasks.is_empty() {
        cards = cards.child(div().text_color(p.text_secondary).child(t("No file operations")));
    }
    // Newest first: what the user just started is at the top.
    for task in ops.tasks.iter().rev() {
        cards = cards.child(card::card(task, p, reduced, selection, cx));
    }
    div()
        .id("ops-panel")
        .occlude()
        .absolute()
        .right(px(16.0))
        .bottom(px(m::STATUS_BAR_HEIGHT + 12.0))
        .w(px(m::OPS_PANEL_WIDTH))
        .min_w(px(m::OPS_PANEL_MIN_WIDTH))
        .max_h(px(max_height))
        .flex()
        .flex_col()
        .rounded(px(m::RADIUS_OVERLAY as f32))
        .bg(p.popup)
        .border_1()
        .border_color(mix(p.divider, p.text, 0.2))
        .shadow_lg()
        .text_color(p.text)
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .px(px(12.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(p.divider)
                .child(title_row)
                .child(header(ops, p, reduced)),
        )
        .child(cards)
        .into_any_element()
}

fn header(ops: &Operations, p: &Palette, reduced: bool) -> impl IntoElement {
    let active = ops.active_count();
    let summary = div().flex_1().min_w_0().truncate().text_size(px(m::FONT_BODY + 1.0)).child(ops.summary());
    let mut row = div().flex().items_center().gap(px(8.0)).child(summary);
    if active > 0 {
        let pause = if ops.all_paused() { t("Resume all") } else { t("Pause all") };
        row = row
            .child(button("ops-pause-all", pause, p).on_click(|_, _, cx| {
                cx.update_global::<Operations, _>(|ops, _| ops.pause_or_resume_all());
            }))
            .child(button("ops-cancel-all", t("Cancel all"), p).on_click(|_, _, cx| {
                cx.update_global::<Operations, _>(|ops, _| ops.cancel_all());
            }));
    }
    let errors = ops.error_count() > 0;
    let finished = ops.tasks.iter().any(|t| t.is_finished());
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(row)
        .when(active > 0, |d| d.child(progress::bar(&ops.total_glide, ops.is_indeterminate(), 6.0, p, reduced)))
        .when(errors || finished, |d| {
            d.child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .when(errors, |d| {
                        let text = ops.all_errors_text();
                        d.child(
                            button("ops-copy-errors", t("Copy all errors"), p)
                                .tooltip(Tooltip::text(t("Copy every error to the clipboard")))
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                                }),
                        )
                    })
                    .when(finished, |d| {
                        d.child(button("ops-remove-finished", t("Remove finished"), p).on_click(|_, _, cx| {
                            cx.update_global::<Operations, _>(|ops, _| ops.remove_finished());
                        }))
                    }),
            )
        })
}
