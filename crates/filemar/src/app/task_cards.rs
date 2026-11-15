//! The cards of the window's small background jobs (`crate::tasks`, e.g. "Copy hash") at the bottom center of the
//! file list, like FileMan's info bar: a slim rounded card with the job's text, a thin progress bar, "Cancel" (ends
//! the job) and ✕ (hides the card; the job goes on and reports in the status bar).

use super::Root;
use crate::ops::progress;
use crate::shared::Shared;
use crate::tasks::Tasks;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::{Tooltip, controls};
use filemar_core::i18n::t;
use filemar_core::settings::ReduceMotion;
use gpui::{
    AnyElement, Context, EntityId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

/// Widest card (FileMan's info bar).
const CARD_MAX_WIDTH: f32 = 560.0;

impl Root {
    /// The cards of the jobs of this window's lists; `None` while there is none.
    pub(super) fn task_cards(&self, p: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !Tasks::tick(cx) {
            return None;
        }
        let mut lists: Vec<EntityId> =
            self.tabs.tabs.iter().filter_map(|t| t.list.as_ref().map(|l| l.entity_id())).collect();
        lists.extend(self.second.as_ref().map(|s| s.list.entity_id()));
        let reduced = Shared::get(cx).settings.reduce_motion == ReduceMotion::On;
        let mut stack = div().flex().flex_col().items_center().gap(px(8.0));
        let mut shown = false;
        for task in cx.global::<Tasks>().list.iter().filter(|t| !t.hidden && lists.contains(&t.list)) {
            shown = true;
            let id = task.id;
            let cancelled = task.control.is_cancelled();
            let fraction = task.progress.fraction();
            let current = if cancelled {
                t("Cancelling …").to_owned()
            } else {
                task.progress.current.lock().map(|c| c.clone()).unwrap_or_default()
            };
            let bar = progress::bar(&task.glide, fraction.is_none(), 4.0, p, reduced);
            let cancel = (!cancelled).then(|| {
                // Passive: a click must leave the keyboard focus in the file list.
                controls::small_button(("task-cancel", id), t("Cancel"), true, p).passive().on_click(cx.listener(
                    move |_, _, _, cx| {
                        Tasks::cancel(id, cx);
                        cx.notify();
                    },
                ))
            });
            let hover = mix(p.popup, p.text, 0.08);
            let close = div()
                .id(("task-hide", id))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .tooltip(Tooltip::text(t("Hide; the task goes on")))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |_, _, _, cx| {
                    Tasks::hide(id, cx);
                    cx.notify();
                }))
                .child(crate::glyphs::glyph(crate::glyphs::Glyph::Close, 14.0, p.text_secondary));
            let text = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(task.title.clone()))
                .child(div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).truncate().child(current));
            stack = stack.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .w(px(CARD_MAX_WIDTH))
                    .max_w_full()
                    .px(px(14.0))
                    .py(px(8.0))
                    .bg(p.popup)
                    .rounded(px(m::RADIUS_CONTROL as f32 * 2.0))
                    .border_1()
                    .border_color(p.divider)
                    .shadow_md()
                    .text_size(px(m::FONT_BODY))
                    .child(div().flex().items_center().gap(px(10.0)).child(text).children(cancel).child(close))
                    .child(bar),
            );
        }
        // Clicks on the cards stay there (the list behind them does not react).
        shown
            .then(|| {
                let stack = stack.id("task-cards").occlude();
                div().absolute().left(px(16.0)).right(px(16.0)).bottom(px(16.0)).flex().justify_center().child(stack)
            })
            .map(IntoElement::into_any_element)
    }
}
