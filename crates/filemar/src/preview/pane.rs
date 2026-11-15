//! The preview pane right of the file list (Alt+P): name and caption of the focused item above its preview. Its
//! left edge is dragged to resize it; the width is saved in the settings (`preview_width`). With the setting
//! `pane_system_previews` the system's preview handlers show the types they handle (Windows: PDF, Office, mail) in
//! a native window over the pane; that window hides while something of filemar's covers the pane (quick look,
//! dialogs, menus, the command palette), since a native window would stay on top of it.

use super::native::NativeSlot;
use super::{Content, HasPreview, Preview};
use crate::shared::Shared;
use crate::theme::{self, metrics as m};
use crate::widgets::drag;
use filemar_core::i18n::t;
use gpui::{
    BorrowAppContext as _, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, Render, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::path::PathBuf;

/// Widest the pane gets (also never more than the window minus the list's minimum).
const MAX_WIDTH: f32 = 900.0;
/// The list keeps at least this much room.
const LIST_MIN: f32 = 240.0;

pub struct PreviewPane {
    preview: Preview,
    /// Width while dragging (saved when the drag ends); else the settings' width.
    drag: Option<(f32, Pixels, f32)>,
    width: f32,
    /// The system's preview host, attached while the setting `pane_system_previews` is on.
    native: Option<NativeSlot>,
    /// Something of filemar's lies over the pane: the native preview hides.
    covered: bool,
}

impl HasPreview for PreviewPane {
    fn preview(&mut self) -> &mut Preview {
        &mut self.preview
    }
}

impl PreviewPane {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let shared = Shared::get(cx);
        let width = if shared.settings.preview_width > 0.0 { shared.settings.preview_width } else { m::PREVIEW_WIDTH };
        let native = shared.settings.pane_system_previews;
        PreviewPane {
            preview: Preview::new(shared.platform, native, cx),
            drag: None,
            width,
            native: None,
            covered: false,
        }
    }

    /// Whether something of filemar's lies over the pane (the native preview hides meanwhile).
    pub fn set_covered(&mut self, covered: bool, cx: &mut Context<Self>) {
        if self.covered != covered {
            self.covered = covered;
            cx.notify();
        }
    }

    /// Follows the setting `pane_system_previews`: attaches or drops the host and reloads the item when it changed.
    fn sync_native(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = Shared::get(cx).settings.pane_system_previews;
        self.preview.set_native(on);
        if !on {
            self.native = None;
        } else if self.native.is_none() {
            self.native = NativeSlot::attach(window, cx);
        }
    }

    /// Shows `target` (path, is folder) – the list's focused item; loads it on the worker when it changed.
    pub fn set_target(&mut self, target: Option<(PathBuf, bool)>, cx: &mut Context<Self>) {
        if self.preview.set_target(target) {
            cx.notify();
        }
    }

    /// Frees the shown preview (the pane is being hidden).
    pub fn clear(&mut self, window: &mut Window) {
        self.preview.clear(window);
        self.native = None;
    }

    fn edge_down(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.drag = Some((self.width, e.position.x, self.width));
        cx.stop_propagation();
        cx.notify();
    }

    fn drag_move(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((start_width, start_x, _)) = self.drag else { return };
        let max = MAX_WIDTH.min(f32::from(window.viewport_size().width) - LIST_MIN).max(m::PREVIEW_MIN_WIDTH);
        let width = (start_width + f32::from(start_x - at.x)).clamp(m::PREVIEW_MIN_WIDTH, max).round();
        if width != self.width {
            self.width = width;
            self.drag = Some((start_width, start_x, width));
            cx.notify();
        }
    }

    /// One zoom step of the text (Ctrl+mouse wheel over the pane); saved in the settings.
    fn zoom(&mut self, larger: bool, cx: &mut Context<Self>) {
        cx.update_global::<Shared, _>(|s, _| {
            if let Some(zoom) = filemar_core::zoom::pane_step(s.settings.preview_zoom, larger) {
                s.settings.preview_zoom = zoom;
                s.save_settings();
            }
        });
        cx.notify();
    }

    fn drag_end(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_none() {
            return;
        }
        let width = self.width;
        cx.update_global::<Shared, _>(|s, _| {
            if (s.settings.preview_width - width).abs() > 0.5 {
                s.settings.preview_width = width;
                s.save_settings();
            }
        });
        cx.notify();
    }
}

impl Render for PreviewPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_native(window, cx);
        let p = theme::palette(Shared::get(cx).settings.theme, window);
        let zoom = Shared::get(cx).settings.preview_zoom;
        self.preview.zoom = zoom;
        // Images zoom themselves (Ctrl+wheel over the image); a system preview draws itself.
        let zoomable = !matches!(self.preview.content, Content::Image(_) | Content::Native);
        let name = self
            .preview
            .target()
            .map(|path| path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy()).into_owned());
        let caption = self.preview.caption();
        let body = self.preview.body(t("preview.select_file_preview"), p, window, cx);
        if let Some(native) = self.native.as_mut() {
            native.place(&mut self.preview, !self.covered, window);
        }
        let dragging = self.drag.is_some();
        let edge = div()
            .id("preview_edge")
            .absolute()
            .left(px(-m::SPLITTER_GRIP / 2.0))
            .top_0()
            .bottom_0()
            .w(px(m::SPLITTER_GRIP))
            .cursor_col_resize()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::edge_down))
            .child(
                div()
                    .absolute()
                    .left(px(m::SPLITTER_GRIP / 2.0 - if dragging { 1.0 } else { 0.5 }))
                    .top_0()
                    .bottom_0()
                    .w(px(if dragging { 2.0 } else { 1.0 }))
                    .bg(p.divider)
                    .when(dragging, |d| d.bg(p.accent))
                    .hover(|s| s.bg(p.accent)),
            );
        div()
            .relative()
            .flex_none()
            .w(px(self.width))
            .h_full()
            .flex()
            .flex_col()
            .bg(p.content)
            .text_color(p.text)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px(px(12.0))
                    .py(px(10.0))
                    .when_some(name, |d, name| {
                        d.child(
                            div()
                                .text_size(px((m::FONT_BODY + 2.0) * zoom))
                                .whitespace_nowrap()
                                .text_ellipsis_middle()
                                .child(name),
                        )
                    })
                    .when_some(caption, |d, caption_text| {
                        let caption = div().text_size(px(m::FONT_SMALL * zoom)).text_color(p.text_secondary);
                        d.child(caption.child(caption_text))
                    })
                    .child(div().flex_1().min_h_0().mt(px(6.0)).child(body)),
            )
            .when(zoomable, |d| {
                let pane = cx.weak_entity();
                d.child(crate::widgets::wheel_zoom::ctrl_wheel(move |larger, _, cx| {
                    let _ = pane.update(cx, |pane, cx| pane.zoom(larger, cx));
                }))
            })
            .child(edge)
            .when(dragging, |d| d.child(drag::tracker(cx, Self::drag_move, Self::drag_end)))
    }
}
