//! The card stack at the bottom center of the file list: the cards of the file operations this window shows
//! (`crate::ops::card`). From three operations on, one summary
//! card stands for them (`4 file operations`, `41 % · 1 waits for a decision · about 1 min left`, the overall bar,
//! Pause all, ⋯ with Cancel all / Copy all errors / Remove finished, ✕); its chevron folds the single cards out above
//! it, the height animated. While the pointer is on the stack, finished cards do not go away by themselves.

use super::Root;
use crate::anim;
use crate::ops::card::{self, CardCtx};
use crate::ops::look::{self, Icon};
use crate::ops::{Operations, progress};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::Tooltip;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    AnyElement, BorrowAppContext as _, ClipboardItem, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
    px,
};
use std::rc::Rc;

impl Root {
    /// The stack of cards; `None` while there is none.
    pub(super) fn card_stack(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let reduced = Self::reduced_motion(cx);
        let mut stack = div().flex().flex_col().items_center().gap(px(8.0)).max_w_full();
        let notice = Self::settings_notice_card(p, cx);
        let ops = self.op_cards(p, reduced, window, cx);
        let shown = notice.is_some() || ops.is_some();
        stack = stack.children(notice).children(ops);
        let id = self.id.clone();
        // Clicks on the cards stay there (the list behind them does not react).
        let stack = stack.id("card-stack").occlude().on_hover(move |hovered, _, cx| {
            cx.update_global::<Operations, _>(|ops, _| ops.set_hover(&id, *hovered));
            if !*hovered {
                crate::ops::expire(cx);
            }
        });
        shown.then(|| {
            div()
                .absolute()
                .left(px(16.0))
                .right(px(16.0))
                .bottom(px(16.0))
                .flex()
                .justify_center()
                .child(stack)
                .into_any_element()
        })
    }

    /// The operations' cards: each one, or from [`m::OPS_STACK_FROM`] on the summary card with the single cards
    /// folded out above it.
    fn op_cards(
        &mut self,
        p: &'static Palette,
        reduced: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ops = Operations::get(cx);
        let count = ops.cards(&self.id).count();
        // The jobs view shows every operation itself: no cards above it.
        if count == 0 || self.tabs.active_tab().is_jobs() {
            return None;
        }
        let undo = self.fops.undo_top.map(|op| {
            let root = cx.entity();
            let undo: card::Undo = Rc::new(move |window, cx| {
                root.update(cx, |root, cx| {
                    root.undo(window, cx);
                    cx.notify();
                });
            });
            (op, undo)
        });
        let ctx = CardCtx { p, reduced, selection: &self.fops.selection, undo };
        let cards: Vec<AnyElement> = ops.cards(&self.id).map(|task| card::card(task, &ctx, cx)).collect();
        let column = div().flex().flex_col().items_center().gap(px(8.0)).max_w_full();
        if count < m::OPS_STACK_FROM {
            return Some(column.children(cards).into_any_element());
        }
        let (now, duration) = (anim::now(), anim::duration(m::MOTION_COLLAPSE, &Shared::get(cx).settings));
        let anim = &mut self.fops.stack_anim;
        anim.set(if self.fops.stack_open { 1.0 } else { 0.0 }, now, duration);
        let (open, moving) = (anim.get(now, duration), anim.is_moving(now, duration));
        let summary = self.summary_card(count, p, reduced, cx);
        if open <= 0.0 && !moving {
            return Some(column.child(summary).into_any_element());
        }
        let measured = self.fops.stack_height.clone();
        let natural = measured.get();
        let max = f32::from(window.viewport_size().height) * m::OPS_STACK_MAX_SHARE;
        let measure = canvas(move |bounds, _, _| measured.set(f32::from(bounds.size.height)), |_, _, _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full();
        let singles = div()
            .id("op-singles")
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .pb(px(8.0))
            .max_h(px(max))
            .overflow_y_scroll()
            .child(measure)
            .children(cards);
        let singles = if moving {
            // Folding out or in: the cards are clipped to the animated share of their measured height.
            let full = if natural > 0.0 { natural } else { max };
            let frame = canvas(
                |_, _, _| {},
                |_, _, window, cx| {
                    anim::request_frame(window, cx);
                },
            );
            div().flex_none().overflow_hidden().h(px(full * open)).child(singles).child(frame.size(px(0.0)))
        } else {
            div().flex_none().child(singles)
        };
        Some(column.gap(px(0.0)).child(singles).child(summary).into_any_element())
    }

    /// The card standing for all operations of this window.
    fn summary_card(&self, count: usize, p: &'static Palette, reduced: bool, cx: &mut Context<Self>) -> AnyElement {
        let ops = Operations::get(cx);
        let open = self.fops.stack_open;
        let (icon, tip) =
            if open { (Icon::FoldIn, t("ops.hide_operations")) } else { (Icon::FoldOut, t("ops.show_operations")) };
        let fold = div()
            .id("ops-fold")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(10.0))
            .cursor_pointer()
            .tooltip(Tooltip::text(tip))
            .on_click(cx.listener(|root, _, _, cx| {
                root.fops.stack_open = !root.fops.stack_open;
                cx.notify();
            }))
            .child(look::icon_cell(icon, p.text_secondary))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(tf!("ops.file_operations", count)))
                    .child(look::sub(p).child(card::summary_line(ops))),
            );
        let active = ops.active_count() > 0;
        let pause = ops.any_pausable().then(|| {
            let label = if ops.all_paused() { t("ops.resume_all") } else { t("ops.pause_all") };
            look::button("ops-pause-all", label, false, p).on_click(|_, _, cx| {
                cx.update_global::<Operations, _>(|ops, _| ops.pause_or_resume_all());
            })
        });
        let more = look::icon_button("ops-more", Icon::More, p).tooltip(Tooltip::text(t("ops.more"))).on_click(
            cx.listener(|root, e: &gpui::ClickEvent, window, cx| root.open_ops_menu(e.position(), window, cx)),
        );
        let id = self.id.clone();
        let hide = look::icon_button("ops-hide-all", Icon::Close, p)
            .tooltip(Tooltip::text(t("ops.hide_operations_go")))
            .on_click(move |_, _, cx| {
                let running = cx.update_global::<Operations, _>(|ops, _| ops.hide_all(&id));
                card::notice_hidden(running, cx);
            });
        let header = div().flex().items_center().gap(px(10.0)).child(fold).children(pause).child(more).child(hide);
        look::card(p)
            .child(header)
            .when(active, |d| {
                let bar = progress::bar(&ops.total_glide, ops.is_indeterminate(), 4.0, p, reduced);
                d.child(look::indented().child(bar))
            })
            .into_any_element()
    }

    /// ⋯ of the summary card: Cancel all, Copy all errors, Remove finished.
    fn open_ops_menu(&mut self, at: gpui::Point<gpui::Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let ops = Operations::get(cx);
        let (active, errors, finished) =
            (ops.active_count() > 0, ops.error_count() > 0, ops.tasks.iter().any(|t| t.is_finished()));
        let entries = vec![
            MenuEntry::item(t("ops.cancel_all"), |_, cx| {
                cx.update_global::<Operations, _>(|ops, _| ops.cancel_all());
            })
            .enabled(active),
            MenuEntry::item(t("ops.copy_all_errors"), |_, cx| {
                let text = Operations::get(cx).all_errors_text();
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            })
            .enabled(errors),
            MenuEntry::item(t("ops.remove_finished"), |_, cx| {
                cx.update_global::<Operations, _>(|ops, _| ops.remove_finished());
            })
            .enabled(finished),
        ];
        self.open_menu(entries, at, window, cx);
    }
}
