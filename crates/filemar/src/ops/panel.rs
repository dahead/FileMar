//! The "File operations" panel: a floating card inside the app window (at the bottom right until the user moves it)
//! with the overall progress at the top and one card per operation below, newest first. Closing it never stops
//! anything; it opens again from the status bar, Edit → Show file operations, by itself after 1.5 s, or for a
//! conflict, and closes by itself shortly after everything is done (the window decides, `app/file_ops.rs`). It can
//! be minimized to its header (summary and overall progress). The window owns this state ([`panel`] gets callbacks).

use super::card::{CardAnims, CardCtx};
use super::{Operations, card, progress};
use crate::anim;
use crate::glyphs::{self, Glyph};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::selectable::Selectable;
use crate::widgets::{Tooltip, button, flat_button};
use filemar_core::i18n::t;
use gpui::{
    AnyElement, App, BorrowAppContext as _, ClipboardItem, CursorStyle, Entity, FontWeight, InteractiveElement as _,
    IntoElement, MouseButton, MouseMoveEvent, ParentElement as _, Pixels, Point, Size, StatefulInteractiveElement as _,
    Styled as _, Window, canvas, div, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// Where the panel is in its window: distances from the right and bottom edges and its size (`height: None`: as
/// tall as its cards need). It starts at the bottom right; the title moves it, the top left corner resizes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub right: f32,
    pub bottom: f32,
    pub width: f32,
    pub height: Option<f32>,
}

impl Default for Place {
    fn default() -> Self {
        Place { right: 16.0, bottom: m::STATUS_BAR_HEIGHT + 12.0, width: m::OPS_PANEL_WIDTH, height: None }
    }
}

/// What the pointer holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    /// The title: the panel moves.
    Move,
    /// The top left corner: it follows the pointer.
    Resize,
}

/// A move or resize in progress: where it started.
#[derive(Clone, Copy, Debug)]
pub struct PanelDrag {
    pub grab: Grab,
    pub start: Point<Pixels>,
    pub from: Place,
}

/// The smallest height the corner can make.
const MIN_HEIGHT: f32 = 160.0;

impl PanelDrag {
    /// The place with the pointer at `now`, kept inside a window of `size` (below the title bar).
    pub fn place(&self, now: Point<Pixels>, size: Size<Pixels>) -> Place {
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        let (x, y) = (f32::from(now.x), f32::from(now.y));
        let mut place = self.from;
        match self.grab {
            Grab::Move => {
                let (dx, dy) = (x - f32::from(self.start.x), y - f32::from(self.start.y));
                place.right = (self.from.right - dx).clamp(0.0, (w - place.width).max(0.0));
                place.bottom = (self.from.bottom - dy).clamp(0.0, (h - m::TITLE_BAR_HEIGHT - MIN_HEIGHT).max(0.0));
            }
            Grab::Resize => {
                let max_w = (w - place.right).max(m::OPS_PANEL_MIN_WIDTH);
                place.width = (w - place.right - x).clamp(m::OPS_PANEL_MIN_WIDTH, max_w);
                let max_h = (h - m::TITLE_BAR_HEIGHT - place.bottom).max(MIN_HEIGHT);
                place.height = Some((h - place.bottom - y).clamp(MIN_HEIGHT, max_h));
            }
        }
        place
    }
}

type Close = Rc<dyn Fn(&mut Window, &mut App)>;
type GrabAt = Rc<dyn Fn(Grab, Point<Pixels>, &mut App)>;
type Moved = Rc<dyn Fn(&MouseMoveEvent, &mut Window, &mut App)>;
type Hover = Rc<dyn Fn(bool, &mut App)>;

/// What the window does for its panel.
pub struct Actions {
    /// Hides the panel (the operations keep running).
    pub close: Close,
    /// Minimizes the panel to its header, or expands it again.
    pub minimize: Close,
    /// Starts moving or resizing it at a pointer position.
    pub grab: GrabAt,
    /// The pointer moved over the panel (a move or resize in progress follows it).
    pub moved: Moved,
    /// The pointer entered (true) or left the panel (it does not close by itself under the pointer).
    pub hover: Hover,
}

/// The window's state of its panel.
pub struct View<'a> {
    pub place: Place,
    /// Only the header: summary and overall progress.
    pub minimized: bool,
    pub selection: &'a Entity<Selectable>,
    pub anims: &'a CardAnims,
}

/// The panel for one window.
pub fn panel(
    p: &'static Palette,
    reduced: bool,
    view: View,
    actions: Actions,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let ops = Operations::get(cx);
    let View { place, minimized, selection, anims } = view;
    let Actions { close, minimize, grab, moved, hover } = actions;
    // As tall as its cards need (or as set), up to the space above it (a conflict shows its buttons at once).
    let free = f32::from(window.viewport_size().height) - m::TITLE_BAR_HEIGHT - place.bottom - 12.0;
    let max_height = free.max(MIN_HEIGHT);
    let move_grab = grab.clone();
    let (min_glyph, min_tip) = if minimized { (Glyph::Restore, t("Expand")) } else { (Glyph::Minimize, t("Minimize")) };
    let expand = minimize.clone();
    let title_row = div()
        .id("ops-title")
        .cursor(CursorStyle::OpenHand)
        .on_mouse_down(MouseButton::Left, move |e, _, cx| move_grab(Grab::Move, e.position, cx))
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(t("File operations")))
        .child(
            flat_button("ops-minimize", p)
                .tooltip(Tooltip::text(min_tip))
                .child(glyphs::glyph(min_glyph, 14.0, p.text))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| minimize(window, cx)),
        )
        .child(
            flat_button("ops-close", p)
                .tooltip(Tooltip::text(t("Close (the operations keep running)")))
                .child("✕")
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| close(window, cx)),
        );
    let top = div().flex().flex_col().gap(px(6.0)).px(px(12.0)).py(px(10.0)).child(title_row);
    let mut panel = div()
        .id("ops-panel")
        .occlude()
        .absolute()
        .right(px(place.right))
        .bottom(px(place.bottom))
        .w(px(place.width))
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
        .on_hover(move |hovered, _, cx| hover(*hovered, cx))
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_mouse_move(move |e, window, cx| moved(e, window, cx));
    if minimized {
        // One clickable line under the title: what runs and how far it is; a click shows the cards again.
        let summary = div()
            .id("ops-mini")
            .cursor_pointer()
            .tooltip(Tooltip::text(t("Show the file operations")))
            .on_click(move |_, window, cx| expand(window, cx))
            .child(header(ops, p, reduced, false));
        return panel.child(top.child(summary)).into_any_element();
    }
    let ctx = CardCtx {
        p,
        reduced,
        selection,
        collapsible: ops.tasks.len() > 1,
        anims,
        now: anim::now(),
        duration: anim::duration(m::MOTION_COLLAPSE, &crate::shared::Shared::get(cx).settings),
    };
    anims.borrow_mut().retain(|id, _| ops.tasks.iter().any(|t| t.id == *id));
    let mut cards =
        div().id("ops-cards").flex().flex_col().gap(px(8.0)).p(px(12.0)).overflow_y_scroll().flex_1().min_h_0();
    if ops.tasks.is_empty() {
        cards = cards.child(div().text_color(p.text_secondary).child(t("No file operations")));
    }
    let mut animating = false;
    // Newest first: what the user just started is at the top.
    for task in ops.tasks.iter().rev() {
        let (element, moving) = card::card(task, &ctx, cx);
        animating |= moving;
        cards = cards.child(element);
    }
    if animating {
        // Next frame while a card grows or shrinks (asked for while painting).
        cards = cards.child(
            canvas(
                |_, _, _| {},
                |_, _, window, cx| {
                    anim::request_frame(window, cx);
                },
            )
            .absolute()
            .size(px(0.0)),
        );
    }
    panel = panel
        .when_some(place.height, |d, h| d.h(px(h.min(max_height))))
        .child(top.border_b_1().border_color(p.divider).child(header(ops, p, reduced, true)))
        .child(cards)
        .child(
            // The resize corner (top left: the panel sits at the bottom right).
            div()
                .id("ops-resize")
                .absolute()
                .top_0()
                .left_0()
                .size(px(m::RESIZE_BORDER * 2.0))
                .cursor(CursorStyle::ResizeUpLeftDownRight)
                .on_mouse_down(MouseButton::Left, move |e, _, cx| {
                    cx.stop_propagation();
                    grab(Grab::Resize, e.position, cx);
                }),
        );
    panel.into_any_element()
}

/// Summary and overall progress; with `buttons` also Pause / Cancel all, Copy all errors and Remove finished.
fn header(ops: &Operations, p: &Palette, reduced: bool, buttons: bool) -> impl IntoElement {
    let active = ops.active_count();
    let summary = div().flex_1().min_w_0().truncate().text_size(px(m::FONT_BODY + 1.0)).child(ops.summary());
    let mut row = div().flex().items_center().gap(px(8.0)).child(summary);
    if active > 0 && buttons {
        let pause = if ops.all_paused() { t("Resume all") } else { t("Pause all") };
        row = row
            .child(button("ops-pause-all", pause, p).passive().on_click(|_, _, cx| {
                cx.update_global::<Operations, _>(|ops, _| ops.pause_or_resume_all());
            }))
            .child(button("ops-cancel-all", t("Cancel all"), p).passive().on_click(|_, _, cx| {
                cx.update_global::<Operations, _>(|ops, _| ops.cancel_all());
            }));
    }
    let errors = buttons && ops.error_count() > 0;
    let finished = buttons && ops.tasks.iter().any(|t| t.is_finished());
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
                        d.child(
                            button("ops-copy-errors", t("Copy all errors"), p)
                                .passive()
                                .tooltip(Tooltip::text(t("Copy every error to the clipboard")))
                                .on_click(move |_, _, cx| {
                                    let text = cx.global::<Operations>().all_errors_text();
                                    cx.write_to_clipboard(ClipboardItem::new_string(text))
                                }),
                        )
                    })
                    .when(finished, |d| {
                        d.child(button("ops-remove-finished", t("Remove finished"), p).passive().on_click(
                            |_, _, cx| {
                                cx.update_global::<Operations, _>(|ops, _| ops.remove_finished());
                            },
                        ))
                    }),
            )
        })
}
