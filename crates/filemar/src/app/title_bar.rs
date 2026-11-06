//! Own title bar (undecorated window): free space moves the window and double-click maximizes; caption buttons
//! on the right (Windows 11 layout on every platform); resize at the window edges. The tabs move in here in
//! phase 6 – the free space left and right of them stays (`filemar-ui` §3).

use super::App;
use crate::theme::{self, Palette, metrics as m};
use egui::{Color32, CursorIcon, Pos2, Rect, ResizeDirection, Sense, Stroke, Ui, ViewportCommand, vec2};

#[derive(Clone, Copy, PartialEq)]
enum Caption {
    Minimize,
    Maximize,
    Close,
}

impl App {
    pub(super) fn title_bar(&mut self, ui: &mut Ui) {
        let palette = theme::palette(self.settings.theme, ui);
        let rect = ui.max_rect();
        let ctx = ui.ctx().clone();
        let (maximized, fullscreen) =
            ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));

        // Background first, so the buttons added afterwards get the pointer.
        let drag = ui.interact(rect, ui.scope_id().with("title_drag"), Sense::click_and_drag());
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        } else if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let title_pos = rect.left_center() + vec2(m::TITLE_BAR_LEFT_GAP + 8.0, 0.0);
        let font = egui::TextStyle::Body.resolve(ui.style());
        // Until the tabs and the address bar arrive (phase 6) the title shows the folder.
        let title = self.list.as_ref().map(|l| l.folder().to_string_lossy());
        let title = title.as_deref().unwrap_or(filemar_core::APP_NAME);
        ui.painter().text(title_pos, egui::Align2::LEFT_CENTER, title, font, palette.text_secondary);

        if fullscreen {
            return;
        }
        let mut x = rect.right();
        for caption in [Caption::Close, Caption::Maximize, Caption::Minimize] {
            let button =
                Rect::from_min_max(Pos2::new(x - m::CAPTION_BUTTON_WIDTH, rect.top()), Pos2::new(x, rect.bottom()));
            x -= m::CAPTION_BUTTON_WIDTH;
            if caption_button(ui, button, caption, maximized, palette) {
                ctx.send_viewport_cmd(match caption {
                    Caption::Minimize => ViewportCommand::Minimized(true),
                    Caption::Maximize => ViewportCommand::Maximized(!maximized),
                    Caption::Close => ViewportCommand::Close,
                });
            }
        }
    }

    /// Resize handles along the window edges (the window has no system frame). Call before the panels.
    pub(super) fn resize_edges(&self, ctx: &egui::Context) {
        let (maximized, fullscreen) =
            ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));
        if maximized || fullscreen {
            return;
        }
        let (screen, hover, pressed) =
            ctx.input(|i| (i.content_rect(), i.pointer.hover_pos(), i.pointer.primary_pressed()));
        let Some(pos) = hover else { return };
        let b = m::RESIZE_BORDER;
        let (left, right) = (pos.x < screen.left() + b, pos.x > screen.right() - b);
        let (top, bottom) = (pos.y < screen.top() + b, pos.y > screen.bottom() - b);
        let (direction, cursor) = match (left, right, top, bottom) {
            (true, _, true, _) => (ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest),
            (_, true, true, _) => (ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast),
            (true, _, _, true) => (ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest),
            (_, true, _, true) => (ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast),
            (true, ..) => (ResizeDirection::West, CursorIcon::ResizeWest),
            (_, true, ..) => (ResizeDirection::East, CursorIcon::ResizeEast),
            (_, _, true, _) => (ResizeDirection::North, CursorIcon::ResizeNorth),
            (.., true) => (ResizeDirection::South, CursorIcon::ResizeSouth),
            _ => return,
        };
        ctx.set_cursor_icon(cursor);
        if pressed {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

/// Paints one caption button; returns true when clicked.
fn caption_button(ui: &mut Ui, rect: Rect, caption: Caption, maximized: bool, p: &Palette) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(("caption", caption as u8)), Sense::click());
    let close = caption == Caption::Close;
    // Windows 11: neutral overlay on hover, red for close; pressed is a little dimmer.
    let (fill, glyph) = match (response.is_pointer_button_down_on(), response.hovered(), close) {
        (true, _, true) => (Color32::from_rgb(0xC4, 0x2B, 0x1C).gamma_multiply(0.85), Color32::WHITE),
        (false, true, true) => (Color32::from_rgb(0xC4, 0x2B, 0x1C), Color32::WHITE),
        (true, _, false) => (theme::mix(p.window, p.text, 0.06), p.text_secondary),
        (false, true, false) => (theme::mix(p.window, p.text, 0.10), p.text),
        _ => (Color32::TRANSPARENT, p.text),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 0, fill);
    let c = rect.center();
    let stroke = Stroke::new(1.0, glyph);
    let s = 5.0; // half glyph size: 10 px glyphs like Windows 11
    match caption {
        Caption::Minimize => {
            painter.line_segment([c + vec2(-s, 0.0), c + vec2(s, 0.0)], stroke);
        }
        Caption::Maximize if maximized => {
            painter.rect_stroke(
                Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(8.0, 8.0)),
                1,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([c + vec2(-2.0, -s), c + vec2(s, -s)], stroke);
            painter.line_segment([c + vec2(s, -s), c + vec2(s, 2.0)], stroke);
        }
        Caption::Maximize => {
            painter.rect_stroke(Rect::from_center_size(c, vec2(2.0 * s, 2.0 * s)), 1, stroke, egui::StrokeKind::Inside);
        }
        Caption::Close => {
            painter.line_segment([c + vec2(-s, -s), c + vec2(s, s)], stroke);
            painter.line_segment([c + vec2(-s, s), c + vec2(s, -s)], stroke);
        }
    }
    let tip = match caption {
        Caption::Minimize => "Minimize",
        Caption::Maximize if maximized => "Restore down",
        Caption::Maximize => "Maximize",
        Caption::Close => "Close  Alt+F4",
    };
    response.on_hover_text(tip).clicked()
}
