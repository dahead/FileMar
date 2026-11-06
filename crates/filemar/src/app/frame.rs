//! The window's frame: a thin border in the active tab's folder color (Windows 11 draws it through DWM, elsewhere
//! filemar paints it), the resize grip at the right end of the status bar, and the status bar as a second handle
//! to move the window (double click maximizes, like the title bar).

use super::App;
use crate::theme::{Palette, metrics as m};
use egui::{Color32, CursorIcon, Rect, ResizeDirection, Sense, Stroke, Ui, ViewportCommand, vec2};
use filemar_core::settings::Settings;

/// What the system was last told about the border (sent again only when it changes).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum BorderSent {
    #[default]
    Nothing,
    Color(Option<[u8; 3]>),
}

fn window_state(ctx: &egui::Context) -> (bool, bool) {
    ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)))
}

impl App {
    /// The border around the window in the active tab's folder color (the system's default without one).
    pub(super) fn window_border(&mut self, ctx: &egui::Context, settings: &Settings, p: &Palette) {
        let (maximized, fullscreen) = window_state(ctx);
        let color = if settings.folder_colors.is_empty() {
            None
        } else {
            settings.folder_colors.inherited(&self.tabs.active_tab().path)
        };
        if let Some(chrome) = &self.chrome {
            let wanted = BorderSent::Color(if fullscreen { None } else { color.map(|c| [c.0, c.1, c.2]) });
            if wanted != self.border_sent {
                self.border_sent = wanted;
                if let BorderSent::Color(rgb) = wanted {
                    chrome.set_border_color(rgb);
                }
            }
            return;
        }
        if maximized || fullscreen {
            return;
        }
        let stroke_color = color.map_or(p.divider, |c| Color32::from_rgb(c.0, c.1, c.2));
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("window_border")));
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, stroke_color), egui::StrokeKind::Inside);
    }

    /// The status bar moves the window like the title bar; call it before the bar's own contents.
    pub(super) fn status_bar_handle(&self, ui: &mut Ui) {
        let (maximized, fullscreen) = window_state(ui.ctx());
        if fullscreen {
            return;
        }
        let resp = ui.interact(ui.max_rect(), ui.scope_id().with("status_drag"), Sense::click_and_drag());
        if resp.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        } else if resp.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }

    /// The resize grip at the right end of the status bar (only for a normal window).
    pub(super) fn resize_grip(&self, ui: &mut Ui, p: &Palette) {
        let (maximized, fullscreen) = window_state(ui.ctx());
        if maximized || fullscreen {
            return;
        }
        // The window's corner, not the bar's padded content area.
        let corner = ui.ctx().content_rect().right_bottom();
        let rect = Rect::from_min_max(corner - vec2(m::RESIZE_GRIP, m::RESIZE_GRIP), corner);
        let resp = ui.interact(rect, ui.scope_id().with("resize_grip"), Sense::drag());
        let resp =
            resp.on_hover_cursor(CursorIcon::ResizeSouthEast).on_hover_text(filemar_core::i18n::t("Resize window"));
        if resp.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(ResizeDirection::SouthEast));
        }
        // Six dots in a triangle, like Explorer's and FileMan's grip.
        let color = if resp.hovered() { p.text_secondary } else { p.text_tertiary };
        let corner = rect.right_bottom() - vec2(4.0, 4.0);
        for (dx, dy) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (0, 2)] {
            let c = corner - vec2(dx as f32 * 4.0, dy as f32 * 4.0);
            ui.painter().rect_filled(Rect::from_center_size(c, vec2(2.0, 2.0)), 0.0, color);
        }
    }
}
