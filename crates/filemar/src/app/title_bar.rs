//! Own title bar (undecorated window) with the tabs: free space moves the window, a double click on it maximizes;
//! caption buttons on the right (Windows 11 layout on every platform); resize at the
//! window edges.

use super::{App, Request, Shared};
use crate::tabs::bar::{self, BarEnv};
use crate::theme::{self, Palette, metrics as m};
use egui::{Color32, CursorIcon, Pos2, Rect, ResizeDirection, Sense, Stroke, Ui, ViewportCommand, vec2};

#[derive(Clone, Copy, PartialEq)]
enum Caption {
    Minimize,
    Maximize,
    Close,
}

impl App {
    pub(super) fn title_bar(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let palette = theme::palette(shared.settings.theme, ui);
        let rect = ui.max_rect();
        let ctx = ui.ctx().clone();
        let (maximized, fullscreen) =
            ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));

        // Background first, so the tabs and buttons added afterwards get the pointer.
        let drag = ui.interact(rect, ui.scope_id().with("title_drag"), Sense::click_and_drag());
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        } else if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let captions = if fullscreen { 0.0 } else { 3.0 * m::CAPTION_BUTTON_WIDTH };
        let strip = Rect::from_min_max(
            Pos2::new(rect.left() + m::TITLE_BAR_LEFT_GAP, rect.top()),
            Pos2::new(rect.right() - captions - m::TITLE_BAR_RIGHT_GAP, rect.bottom()),
        );
        if let Some(icons) = self.icons.as_mut() {
            let mut env = BarEnv {
                icons,
                palette,
                settings: &shared.settings,
                reduced_motion: self.reduced_motion,
                low_frame_rate: self.low_frame_rate,
                windows: crate::tabs::menu::Windows { all: &shared.windows, own: &self.id, peers: &shared.peers },
            };
            bar::show(&mut self.tabs, ui, strip, &mut env, &mut self.bar_actions);
        }

        if fullscreen {
            if let Some(chrome) = &self.chrome {
                chrome.set_maximize_button(None);
            }
            return;
        }
        let mut x = rect.right();
        for caption in [Caption::Close, Caption::Maximize, Caption::Minimize] {
            let button =
                Rect::from_min_max(Pos2::new(x - m::CAPTION_BUTTON_WIDTH, rect.top()), Pos2::new(x, rect.bottom()));
            x -= m::CAPTION_BUTTON_WIDTH;
            // Windows 11: the system knows where the maximize button is (snap layouts) and reports its state.
            let system = match (&self.chrome, caption) {
                (Some(chrome), Caption::Maximize) => {
                    let ppp = ctx.pixels_per_point();
                    let px = |v: f32| (v * ppp).round() as i32;
                    chrome.set_maximize_button(Some([
                        px(button.left()),
                        px(button.top()),
                        px(button.right()),
                        px(button.bottom()),
                    ]));
                    Some(chrome.maximize_button())
                }
                _ => None,
            };
            if caption_button(ui, button, caption, maximized, system, palette) {
                match caption {
                    Caption::Minimize if shared.tray && shared.settings.minimize_to_tray => {
                        shared.requests.push(Request::Hide);
                    }
                    Caption::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                    Caption::Maximize => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                    Caption::Close => ctx.send_viewport_cmd(ViewportCommand::Close),
                }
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
/// `system`: the button's state as the system reports it (it gets the pointer instead of egui, see
/// `filemar_platform::chrome`).
fn caption_button(
    ui: &mut Ui,
    rect: Rect,
    caption: Caption,
    maximized: bool,
    system: Option<filemar_platform::chrome::ButtonState>,
    p: &Palette,
) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(("caption", caption as u8)), Sense::click());
    let close = caption == Caption::Close;
    let sys = system.unwrap_or_default();
    let pressed = response.is_pointer_button_down_on() || sys.pressed;
    let hovered = response.hovered() || sys.hovered;
    // Windows 11: neutral overlay on hover, red for close; pressed is a little dimmer.
    let (fill, glyph) = match (pressed, hovered, close) {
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
        Caption::Minimize => filemar_core::i18n::t("Minimize"),
        Caption::Maximize if maximized => filemar_core::i18n::t("Restore down"),
        Caption::Maximize => filemar_core::i18n::t("Maximize"),
        Caption::Close => filemar_core::i18n::t("Close  Alt+F4"),
    };
    response.on_hover_text(tip).clicked()
}
