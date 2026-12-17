//! The card stack at the bottom center of the file list: the cards of the file operations this window shows
//! (`crate::ops::card`). From three operations on, one summary
//! card stands for them (`4 file operations`, `41 % · 1 waits for a decision · about 1 min left`, the overall bar,
//! Pause all, ⋯ with Cancel all / Copy all errors / Remove finished, ✕); its chevron folds the single cards out above
//! it, the height animated. While the pointer is on the stack, finished cards do not go away by themselves.

use super::Root;
use super::file_ops;
use super::part::{MenuRequest, WinCx, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::ops::card::ErrorsOf;
use crate::ops::card::{self, CardCtx};
use crate::ops::look::{self, Icon};
use crate::ops::{Operations, progress};
use crate::widgets::Tooltip;
use crate::widgets::selectable::Selectable;
use filemar_core::session::WindowId;
use filemar_fs::transfer::JobId;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::anim;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, AppContext as _, BorrowAppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, canvas, div,
    prelude::FluentBuilder as _, px,
};
use gpui_popup_menu::MenuItem;
use std::cell::Cell;
use std::rc::Rc;

/// The operations' cards of one window (in the transfers part): whether the single cards are folded out above the
/// summary card, the fold-out as it animates, their measured height, and the selected error text.
pub(super) struct OpCards {
    /// With three or more cards: the single cards are folded out above the summary card.
    open: bool,
    /// The fold-out as it animates (0 = folded in), and the height of the single cards, measured while painting.
    anim: anim::Anim,
    height: Rc<Cell<f32>>,
    /// Selected error text in an operation's card (Ctrl+C copies it; any click elsewhere drops it).
    selection: Entity<Selectable<ErrorsOf>>,
}

impl OpCards {
    pub(super) fn new(cx: &mut Context<Root>) -> Self {
        Self { open: false, anim: anim::Anim::new(0.0), height: Rc::default(), selection: cx.new(Selectable::new) }
    }

    /// The selected error text in a card.
    pub(super) fn selection(&self) -> &Entity<Selectable<ErrorsOf>> {
        &self.selection
    }

    /// Folds the single cards out (a decision is waiting).
    pub(super) fn open(&mut self) {
        self.open = true;
    }

    /// The stack of cards (the stores' notices and the operations'); `None` while there is none. `undo`: the
    /// operation whose done card offers Undo.
    pub(super) fn render(
        &mut self,
        p: &'static Palette,
        undo: Option<JobId>,
        wcx: &mut WinCx<'_, '_>,
    ) -> Option<AnyElement> {
        let reduced = super::ops_view::reduced_motion(wcx.cx);
        let mut stack = div().flex().flex_col().items_center().gap(px(8.0)).max_w_full();
        let notices = super::store_notice::cards(p, wcx.cx);
        let ops = self.op_cards(p, reduced, undo, wcx);
        let shown = !notices.is_empty() || ops.is_some();
        stack = stack.children(notices).children(ops);
        let id = wcx.read.id().to_owned();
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
        undo: Option<JobId>,
        wcx: &mut WinCx<'_, '_>,
    ) -> Option<AnyElement> {
        let (id, window, cx) = (wcx.read.id(), &mut *wcx.window, &mut *wcx.cx);
        let ops = Operations::get(cx);
        let count = ops.tasks().cards(id).count();
        // The jobs view shows every operation itself: no cards above it.
        if count == 0 || wcx.read.tabs().strip().active_tab().kind() == crate::tabs::TabKind::Jobs {
            return None;
        }
        let undo = undo.map(|op| {
            let root = cx.entity();
            let undo: card::Undo = Rc::new(move |window, cx| {
                root.update(cx, |root, cx| {
                    root.with_part(file_ops::at, window, cx, |t, wcx| {
                        t.undo_or_redo(filemar_core::undo::HistoryStep::Undo, wcx)
                    });
                    cx.notify();
                });
            });
            (op, undo)
        });
        let ctx = CardCtx { p, reduced, selection: &self.selection, undo };
        let cards: Vec<AnyElement> = ops.tasks().cards(id).map(|task| card::card(task, &ctx, cx)).collect();
        let column = div().flex().flex_col().items_center().gap(px(8.0)).max_w_full();
        if count < m::OPS_STACK_FROM {
            return Some(column.children(cards).into_any_element());
        }
        let (now, duration) = (anim::now(), anim::duration(m::MOTION_COLLAPSE, SettingsStore::read(cx)));
        let anim = &mut self.anim;
        anim.set(if self.open { 1.0 } else { 0.0 }, now, duration);
        let (open, moving) = (anim.get(now, duration), anim.is_moving(now, duration));
        let summary = self.summary_card(count, p, reduced, id, cx);
        if open <= 0.0 && !moving {
            return Some(column.child(summary).into_any_element());
        }
        let measured = self.height.clone();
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
    fn summary_card(
        &self,
        count: usize,
        p: &'static Palette,
        reduced: bool,
        id: &WindowId,
        cx: &mut Context<Root>,
    ) -> AnyElement {
        let ops = Operations::get(cx);
        let open = self.open;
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
            .on_click(cx.listener(|root, _, window, cx| {
                root.with_part(file_ops::at, window, cx, |t, wcx| {
                    t.cards.open = !t.cards.open;
                    wcx.request(WindowRequest::Notify);
                })
            }))
            .child(look::icon_cell(icon, p.text_secondary))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(tf!("ops.file_operations", count)))
                    .child(look::sub(p).child(card::summary_line(ops.tasks()))),
            );
        let active = ops.tasks().active_count() > 0;
        let pause = ops.tasks().any_pausable().then(|| {
            let label = if ops.tasks().all_paused() { t("ops.resume_all") } else { t("ops.pause_all") };
            look::button("ops-pause-all", label, false, p).on_click(|_, _, cx| {
                cx.update_global::<Operations, _>(|ops, _| ops.pause_or_resume_all());
            })
        });
        let more = look::icon_button("ops-more", Icon::More, p).tooltip(Tooltip::text(t("ops.more"))).on_click(
            cx.listener(|root, e: &gpui::ClickEvent, window, cx| {
                let at = e.position();
                root.with_part(file_ops::at, window, cx, |_, wcx| open_ops_menu(at, wcx))
            }),
        );
        let id = *id;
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
                let bar = progress::bar(ops.tasks().total_glide(), ops.tasks().is_indeterminate(), 4.0, p, reduced);
                d.child(look::indented().child(bar))
            })
            .into_any_element()
    }
}

/// ⋯ of the summary card: Cancel all, Copy all errors, Remove finished.
fn open_ops_menu(at: gpui::Point<gpui::Pixels>, wcx: &mut WinCx<'_, '_>) {
    let ops = Operations::get(wcx.cx);
    let (active, errors, finished) =
        (ops.tasks().active_count() > 0, ops.tasks().error_count() > 0, ops.tasks().iter().any(|t| t.is_finished()));
    let entries = vec![
        MenuItem::new(t("ops.cancel_all"), |_, cx| {
            cx.update_global::<Operations, _>(|ops, _| ops.cancel_all());
        })
        .enabled(active)
        .into(),
        MenuItem::new(t("ops.copy_all_errors"), |_, cx| {
            let text = Operations::get(cx).tasks().all_errors_text();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        })
        .enabled(errors)
        .into(),
        MenuItem::new(t("ops.remove_finished"), |_, cx| {
            cx.update_global::<Operations, _>(|ops, _| ops.remove_finished());
        })
        .enabled(finished)
        .into(),
    ];
    wcx.request(WindowRequest::Menu(MenuRequest::Entries(entries, at, None)));
}
