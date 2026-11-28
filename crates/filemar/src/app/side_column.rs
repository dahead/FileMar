//! The window's right column: the preview pane on top and the pinned shelf below it, each alone filling the column
//! when the other is off. Its left edge is dragged to resize it (saved as `preview_width`); between the two, a
//! splitter sets the shelf's height (saved as `shelf_height`). The pinned shelf takes dropped files like its button.

use super::Root;
use crate::shared::Shared;
use crate::shelf::view::Mode;
use crate::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, BorrowAppContext as _, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, Styled as _, Window, canvas, div, prelude::FluentBuilder as _, px,
};

/// Widest the column gets (also never more than the window minus the list's minimum).
const MAX_WIDTH: f32 = 900.0;
/// The list keeps at least this much room.
const LIST_MIN: f32 = 240.0;
/// The preview pane keeps at least this much height above the shelf.
const PREVIEW_MIN_HEIGHT: f32 = 160.0;

/// A drag of the column's edge or of the splitter: where it started (size and pointer) and the size now.
#[derive(Clone, Copy)]
enum Drag {
    Width { from: f32, at: Pixels, now: f32 },
    Height { from: f32, at: Pixels, now: f32 },
}

#[derive(Default)]
pub(super) struct SideColumn {
    drag: Option<Drag>,
}

impl SideColumn {
    fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    fn column_width(&self, cx: &gpui::App) -> f32 {
        if let Some(Drag::Width { now, .. }) = self.drag {
            return now;
        }
        let w = Shared::get(cx).settings.preview_width;
        if w > 0.0 { w } else { m::PREVIEW_WIDTH }
    }

    fn shelf_height(&self, window: &Window, cx: &gpui::App) -> f32 {
        let h = match self.drag {
            Some(Drag::Height { now, .. }) => now,
            _ => Shared::get(cx).settings.shelf_height,
        };
        let h = if h > 0.0 { h } else { m::SHELF_PANEL_HEIGHT };
        let max = (f32::from(window.viewport_size().height) - PREVIEW_MIN_HEIGHT - 2.0 * m::TITLE_BAR_HEIGHT)
            .max(m::SHELF_PANEL_MIN_HEIGHT);
        h.clamp(m::SHELF_PANEL_MIN_HEIGHT, max)
    }

    /// The line between the preview and the shelf, dragged to change the shelf's height.
    fn shelf_splitter(&self, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
        let active = matches!(self.drag, Some(Drag::Height { .. }));
        div()
            .id("shelf-splitter")
            .relative()
            .flex_none()
            .h(px(1.0))
            .bg(if active { p.accent } else { p.divider })
            .child(
                div()
                    .id("shelf-splitter-grip")
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(-m::SPLITTER_GRIP / 2.0))
                    .h(px(m::SPLITTER_GRIP))
                    .cursor_row_resize()
                    .hover(|s| s.bg(gpui::Rgba { a: 0.5, ..p.accent }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|root, e: &MouseDownEvent, window, cx| {
                            let from = root.side.shelf_height(window, cx);
                            root.side.drag = Some(Drag::Height { from, at: e.position.y, now: from });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .into_any_element()
    }

    /// The column's left edge, dragged to change its width.
    fn column_edge(&self, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
        let active = matches!(self.drag, Some(Drag::Width { .. }));
        div()
            .id("side_edge")
            .absolute()
            .left(px(-m::SPLITTER_GRIP / 2.0))
            .top_0()
            .bottom_0()
            .w(px(m::SPLITTER_GRIP))
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|root, e: &MouseDownEvent, _, cx| {
                    let from = root.side.column_width(cx);
                    root.side.drag = Some(Drag::Width { from, at: e.position.x, now: from });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .left(px(m::SPLITTER_GRIP / 2.0 - if active { 1.0 } else { 0.5 }))
                    .top_0()
                    .bottom_0()
                    .w(px(if active { 2.0 } else { 1.0 }))
                    .bg(if active { p.accent } else { p.divider })
                    .hover(|s| s.bg(p.accent)),
            )
            .into_any_element()
    }

    fn drag_move(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Root>) {
        let viewport = window.viewport_size();
        let next = match self.drag {
            Some(Drag::Width { from, at: start, .. }) => {
                let max = MAX_WIDTH.min(f32::from(viewport.width) - LIST_MIN).max(m::PREVIEW_MIN_WIDTH);
                let now = (from + f32::from(start - at.x)).clamp(m::PREVIEW_MIN_WIDTH, max).round();
                Drag::Width { from, at: start, now }
            }
            Some(Drag::Height { from, at: start, .. }) => {
                let max = (f32::from(viewport.height) - PREVIEW_MIN_HEIGHT - 2.0 * m::TITLE_BAR_HEIGHT)
                    .max(m::SHELF_PANEL_MIN_HEIGHT);
                let now = (from + f32::from(start - at.y)).clamp(m::SHELF_PANEL_MIN_HEIGHT, max).round();
                Drag::Height { from, at: start, now }
            }
            None => return,
        };
        self.drag = Some(next);
        cx.notify();
    }

    fn drag_end(&mut self, cx: &mut Context<Root>) {
        let Some(drag) = self.drag.take() else { return };
        cx.update_global::<Shared, _>(|s, cx| {
            match drag {
                Drag::Width { now, .. } if (s.settings.preview_width - now).abs() > 0.5 => {
                    s.settings.preview_width = now
                }
                Drag::Height { now, .. } if (s.settings.shelf_height - now).abs() > 0.5 => {
                    s.settings.shelf_height = now
                }
                _ => return,
            }
            s.save_settings(cx);
        });
        cx.notify();
    }
}

impl Root {
    /// The right column, while the preview pane is on or the shelf is pinned.
    pub(super) fn side_column(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let pinned = Shared::get(cx).settings.shelf_pinned;
        let preview = self.preview_pane_element();
        if preview.is_none() && !pinned {
            return None;
        }
        if pinned {
            self.shelf.view.update(cx, |v, cx| {
                if v.mode != Mode::Panel {
                    v.mode = Mode::Panel;
                    cx.notify();
                }
            });
        }
        let both = preview.is_some() && pinned;
        let dragging = self.side.dragging();
        let mut column =
            div().relative().flex_none().w(px(self.side.column_width(cx))).h_full().flex().flex_col().bg(p.content);
        if let Some(preview) = preview {
            column = column.child(div().flex_1().min_h_0().child(preview));
        }
        if both {
            column = column.child(self.side.shelf_splitter(p, cx));
        }
        if pinned {
            column = column.child(self.shelf_panel(both, p, window, cx));
        }
        Some(
            column
                .child(self.side.column_edge(p, cx))
                .when(dragging, |d| {
                    d.child(crate::widgets::drag::tracker(
                        cx,
                        |root, at, window, cx| root.side.drag_move(at, window, cx),
                        |root, _, cx| root.side.drag_end(cx),
                    ))
                })
                .into_any_element(),
        )
    }

    fn shelf_panel(
        &self,
        below_preview: bool,
        p: &'static Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let spot = self.shelf.panel.clone();
        let panel = div()
            .id("shelf-panel")
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(p.layer)
            .when(below_preview, |d| d.flex_none().h(px(self.side.shelf_height(window, cx))))
            .when(!below_preview, |d| d.flex_1())
            .child(self.shelf.view.clone())
            .child(canvas(move |b, _, _| spot.set(Some(b)), |_, _, _, _| {}).absolute().inset_0());
        crate::drop::shelf_target(panel, mix(p.layer, p.accent, 0.12)).into_any_element()
    }
}
