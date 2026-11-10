//! The plugins' status bar progress (API 0.5, `PROGRESS_STATUS_BAR`), in the status bar of every window next to the
//! file operations' progress: one progress shows its title and text with a slim bar (and a ✕ when it can be
//! cancelled); several show as "2 tasks" with one bar over all of them and a tooltip listing them.

use super::Root;
use crate::ops::progress;
use crate::plugins::notes::ProgressCard;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::Tooltip;
use filemar_core::i18n::t;
use filemar_core::settings::ReduceMotion;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

/// "Title – text" of a progress (its text: "Cancelling …" once cancelled).
fn line(card: &ProgressCard) -> String {
    let text = if card.cancelled { t("Cancelling …") } else { card.text.as_str() };
    if text.is_empty() { card.title.clone() } else { format!("{} – {}", card.title, text) }
}

impl Root {
    /// The plugins' status bar progress; `None` while there is none.
    pub(super) fn plugin_progress_status(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shared = Shared::get(cx);
        let notes = &shared.plugins.notes;
        let mut shown = notes.in_status_bar();
        let first = shown.next()?;
        let several = shown.next().is_some();
        let reduced = shared.settings.reduce_motion == ReduceMotion::On;
        let (label, tip, glide, indeterminate) = if several {
            let lines: Vec<String> = notes.in_status_bar().map(line).collect();
            let label = filemar_core::tf!("{} tasks", lines.len());
            (label, lines.join("\n"), notes.status_glide, notes.status_indeterminate())
        } else {
            (line(first), line(first), first.glide, first.fraction.is_none())
        };
        let bar = progress::bar(&glide, indeterminate, 4.0, p, reduced);
        let mut row = div()
            .id("plugin-progress")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .max_w(px(m::OPS_STATUS_MAX_WIDTH + m::OPS_STATUS_BAR_WIDTH))
            .tooltip(Tooltip::text(tip))
            .child(div().min_w_0().truncate().child(label))
            .child(div().flex_none().w(px(m::OPS_STATUS_BAR_WIDTH)).child(bar));
        if !several && first.cancellable && !first.cancelled {
            let (plugin, id) = (first.plugin.clone(), first.id);
            let hover = mix(p.layer, p.text, 0.08);
            row = row.child(
                div()
                    .id("plugin-progress-cancel")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(m::STATUS_BAR_HEIGHT - 6.0))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .tooltip(Tooltip::text(t("Cancel")))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        gpui::BorrowAppContext::update_global::<Shared, _>(cx, |s, _| {
                            s.plugins.cancel_progress(&plugin, id)
                        });
                        cx.refresh_windows();
                    }))
                    .child(crate::find::cross(p.text_secondary)),
            );
        }
        Some(row.into_any_element())
    }
}
