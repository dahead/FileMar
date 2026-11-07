//! Quick look (Space): a large preview over the list. The list keeps the keyboard, so the arrow keys move on through
//! the items and the preview follows; Space or Esc closes it, Enter opens the item.

use super::Preview;
use crate::theme::{self, metrics as m};
use egui::{Align2, Color32, Key, Rect, Sense, vec2};
use filemar_core::i18n::t;
use filemar_platform::Platform;
use filemar_platform::preview_host::{PixelRect, PreviewHost};
use std::path::PathBuf;

pub struct QuickLook {
    pub open: bool,
    preview: Preview,
}

pub enum QuickLookAction {
    Close,
    Open,
}

impl QuickLook {
    pub fn new(platform: &'static dyn Platform) -> Self {
        Self { open: false, preview: Preview::new(platform, true) }
    }

    /// Draws quick look for `target` if open; returns what the user asked for. `host` shows the types with a system
    /// preview handler in a native window over the preview area, once quick look is fully open.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        target: Option<(PathBuf, bool)>,
        p: &'static theme::Palette,
        reduced_motion: bool,
        host: Option<&mut Box<dyn PreviewHost>>,
    ) -> Option<QuickLookAction> {
        let t = ctx.animate_bool_with_time(
            egui::Id::unique("quick_look"),
            self.open,
            if reduced_motion { 0.0 } else { m::MOTION_FAST },
        );
        if let Some(host) = &host {
            self.preview.native_state = host.state();
        }
        if t <= 0.0 {
            self.preview.set_target(ctx, None);
            if let Some(host) = host {
                host.hide();
            }
            return None;
        }
        if !self.open {
            // Closing: fade out without loading anything new.
        } else {
            self.preview.set_target(ctx, target);
        }
        let mut action = None;
        if self.open && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            action = Some(QuickLookAction::Close);
        }
        let screen = ctx.content_rect();
        let size = screen.size() * m::QUICK_LOOK_SHARE;
        let rect = Rect::from_center_size(screen.center(), size * (0.96 + 0.04 * t));
        egui::Area::new(egui::Id::unique("quick_look_area"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                // Dim the app behind; a click there closes.
                let dim = ui.interact(screen, ui.scope_id().with("dim"), Sense::click());
                ui.painter().rect_filled(screen, 0, Color32::from_black_alpha((90.0 * t) as u8));
                if dim.clicked() && !rect.contains(dim.interact_pointer_pos().unwrap_or_default()) {
                    action = Some(QuickLookAction::Close);
                }
                let fill = p.popup.gamma_multiply(t);
                ui.painter().rect_filled(rect, m::RADIUS_OVERLAY, fill);
                ui.painter().rect_stroke(
                    rect,
                    m::RADIUS_OVERLAY,
                    egui::Stroke::new(1.0, p.divider.gamma_multiply(t)),
                    egui::StrokeKind::Inside,
                );
                let header = Rect::from_min_size(rect.min, vec2(rect.width(), 44.0));
                if let Some(a) = self.header(ui, header, p) {
                    action = Some(a);
                }
                let body = Rect::from_min_max(header.left_bottom() + vec2(12.0, 0.0), rect.max - vec2(12.0, 12.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
                child.set_clip_rect(body);
                child.set_opacity(t);
                self.preview.body(&mut child, p, filemar_core::i18n::t("Nothing selected"));
            });
        if let Some(host) = host {
            // The native window cannot fade or follow the opening animation: it appears once quick look is open.
            let area = self.preview.native_area().filter(|_| self.open && t >= 1.0);
            match (area, self.preview.target()) {
                (Some(area), Some(path)) => host.show(path, pixel_rect(area, ctx.pixels_per_point())),
                _ => host.hide(),
            }
        }
        action
    }

    fn header(&self, ui: &mut egui::Ui, header: Rect, p: &theme::Palette) -> Option<QuickLookAction> {
        let mut action = None;
        let font = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let mut x = header.left() + 16.0;
        if let Some(path) = self.preview.target() {
            let name = path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy());
            let r =
                ui.painter().text(egui::pos2(x, header.center().y), Align2::LEFT_CENTER, name, font.clone(), p.text);
            x = r.right() + 12.0;
        }
        if let Some(caption) = self.preview.caption() {
            ui.painter().text(egui::pos2(x, header.center().y), Align2::LEFT_CENTER, caption, small, p.text_secondary);
        }
        let close = Rect::from_center_size(header.right_center() - vec2(26.0, 0.0), vec2(30.0, 30.0));
        let resp = ui.interact(close, ui.scope_id().with("ql_close"), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(close, m::RADIUS_CONTROL, theme::mix(p.popup, p.text, 0.08));
        }
        crate::find::cross(ui, close.center(), p.text);
        if resp.on_hover_text(format!("{}  Space", t("Close"))).clicked() {
            action = Some(QuickLookAction::Close);
        }
        let open = Rect::from_center_size(close.left_center() - vec2(44.0, 0.0), vec2(72.0, 28.0));
        let resp = ui.interact(open, ui.scope_id().with("ql_open"), Sense::click());
        let fill = if resp.hovered() { theme::mix(p.popup, p.text, 0.12) } else { theme::mix(p.popup, p.text, 0.06) };
        ui.painter().rect_filled(open, m::RADIUS_CONTROL, fill);
        ui.painter().text(open.center(), Align2::CENTER_CENTER, t("Open"), font, p.text);
        if resp.on_hover_text(format!("{}  Enter", t("Open"))).clicked() {
            action = Some(QuickLookAction::Open);
        }
        ui.painter().hline(header.x_range(), header.bottom() - 0.5, egui::Stroke::new(1.0, p.divider));
        action
    }
}

/// `rect` (logical points) in physical pixels of the window's client area.
fn pixel_rect(rect: Rect, pixels_per_point: f32) -> PixelRect {
    let min = (rect.min.to_vec2() * pixels_per_point).round();
    let max = (rect.max.to_vec2() * pixels_per_point).round();
    PixelRect { x: min.x as i32, y: min.y as i32, width: (max.x - min.x) as i32, height: (max.y - min.y) as i32 }
}
