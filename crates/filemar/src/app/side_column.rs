//! The window's right column: the preview pane on top and the pinned shelf below it, each alone filling the column
//! when the other is off. Its left edge is dragged to resize it (saved as `preview_width`); between the two, a
//! splitter sets the shelf's height (saved as `shelf_height`). The pinned shelf takes dropped files like its button.

use super::Root;
use super::side_panes::column_at;
use crate::app_state::settings_store::SettingsStore;
use filemar_core::settings::PaneSize;
use filemar_ui_base::surface::{Ground, Role, Surfaced as _};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    Point, Styled as _, Window, div, prelude::FluentBuilder as _, px,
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
        SettingsStore::read(cx).layout.preview_width.map_or(m::PREVIEW_WIDTH, PaneSize::get)
    }

    fn shelf_height(&self, window: &Window, cx: &gpui::App) -> f32 {
        let h = match self.drag {
            Some(Drag::Height { now, .. }) => now,
            _ => SettingsStore::read(cx).layout.shelf_height.map_or(m::SHELF_PANEL_HEIGHT, PaneSize::get),
        };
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
                            root.with_part(column_at, window, cx, |c, wcx| {
                                let from = c.shelf_height(wcx.window, wcx.cx);
                                c.drag = Some(Drag::Height { from, at: e.position.y, now: from });
                            });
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
                cx.listener(|root, e: &MouseDownEvent, window, cx| {
                    root.with_part(column_at, window, cx, |c, wcx| {
                        let from = c.column_width(wcx.cx);
                        c.drag = Some(Drag::Width { from, at: e.position.x, now: from });
                    });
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
        SettingsStore::change_if(cx, |s| match drag {
            Drag::Width { now, .. } if moved(s.layout.preview_width, now) => {
                s.layout.preview_width = PaneSize::new(now);
                true
            }
            Drag::Height { now, .. } if moved(s.layout.shelf_height, now) => {
                s.layout.shelf_height = PaneSize::new(now);
                true
            }
            _ => false,
        });
        cx.notify();
    }
}

/// Whether a drag ending at `now` changes the stored size `size`.
fn moved(size: Option<PaneSize>, now: f32) -> bool {
    size.is_none_or(|size| (size.get() - now).abs() > 0.5)
}

impl super::side_panes::SidePanes {
    /// The right column, while the preview pane is on or the shelf is pinned.
    pub(super) fn side_column(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> Option<AnyElement> {
        let pinned = SettingsStore::read(cx).layout.shelf_pinned;
        let preview = self.preview().pane_element();
        if preview.is_none() && !pinned {
            return None;
        }
        if pinned {
            self.shelf().show_as_panel(cx);
        }
        let both = preview.is_some() && pinned;
        let dragging = self.column().dragging();
        let gap = p.material.gap();
        let mut column = div().size_full().flex().flex_col().surface(Role::Panel(Ground::Content), p);
        if let Some(preview) = preview {
            column = column.child(div().flex_1().min_h_0().child(preview));
        }
        if both {
            column = column.child(self.column().shelf_splitter(p, cx));
        }
        if pinned {
            column = column.child(self.shelf().panel(both.then(|| self.column().shelf_height(window, cx)), p));
        }
        Some(
            div()
                .relative()
                .flex_none()
                .w(px(self.column().column_width(cx)))
                .h_full()
                .pr(px(gap))
                .py(px(gap))
                .child(column)
                .child(self.column().column_edge(p, cx))
                .when(dragging, |d| {
                    d.child(crate::widgets::drag::tracker(
                        cx,
                        |root, at, window, cx| {
                            root.with_part(column_at, window, cx, |c, wcx| c.drag_move(at, wcx.window, wcx.cx))
                        },
                        |root, window, cx| root.with_part(column_at, window, cx, |c, wcx| c.drag_end(wcx.cx)),
                    ))
                })
                .into_any_element(),
        )
    }
}
