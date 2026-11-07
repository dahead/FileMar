//! Theme system: palettes ([`palettes`]), sizes and durations ([`metrics`]) and the UI font ([`fonts`]), turned
//! into egui styles. egui keeps a light and a dark style; "System" sets both and lets egui follow the OS, the
//! named themes set the style of their mode and pin it.

pub mod fonts;
pub mod metrics;
pub mod palettes;

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, ThemePreference, Visuals};
use filemar_core::settings::Theme;
use metrics as m;
pub use palettes::Palette;

/// Applies `theme` to the context (instant, for all windows sharing it).
pub fn apply(ctx: &egui::Context, theme: Theme) {
    match palettes::of(theme) {
        None => {
            set_mode(ctx, egui::Theme::Light, palettes::light());
            set_mode(ctx, egui::Theme::Dark, palettes::dark());
            ctx.set_theme(ThemePreference::System);
        }
        Some(palette) => {
            let mode = if palette.dark { egui::Theme::Dark } else { egui::Theme::Light };
            set_mode(ctx, mode, palette);
            ctx.set_theme(mode);
        }
    }
}

/// The palette in effect for `ui` (System resolves to Light or Dark with the OS).
pub fn palette(theme: Theme, ui: &egui::Ui) -> &'static Palette {
    palettes::of(theme).unwrap_or(if ui.visuals().dark_mode { palettes::dark() } else { palettes::light() })
}

/// [`palette`] without a `Ui` (floating windows drawn on the context).
pub fn palette_ctx(theme: Theme, ctx: &egui::Context) -> &'static Palette {
    palettes::of(theme).unwrap_or(if ctx.global_style().visuals.dark_mode {
        palettes::dark()
    } else {
        palettes::light()
    })
}

/// Frame of every modal dialog (Fluent 2): the popup fill, a visible outline, the window shadow and 24 px of
/// padding, so the content never touches the edge.
pub fn dialog_frame(ctx: &egui::Context, p: &Palette) -> egui::Frame {
    egui::Frame::window(&ctx.global_style())
        .fill(p.popup)
        .stroke(Stroke::new(1.0, mix(p.divider, p.text, 0.2)))
        .corner_radius(CornerRadius::same(m::RADIUS_OVERLAY))
        .inner_margin(Margin::same(m::DIALOG_PADDING))
}

/// Linear mix of two colors (`t` = 0 → `a`, 1 → `b`), opaque.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn set_mode(ctx: &egui::Context, mode: egui::Theme, palette: &Palette) {
    ctx.style_mut_of(mode, |style| {
        style.visuals = visuals(palette);
        style.text_styles = [
            (TextStyle::Small, FontId::new(m::FONT_SMALL, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(m::FONT_BODY, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(m::FONT_BODY, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(m::FONT_HEADING, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(m::FONT_MONO, FontFamily::Monospace)),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = egui::vec2(8.0, 4.0);
        spacing.button_padding = egui::vec2(11.0, 5.0);
        spacing.interact_size.y = m::MENU_ITEM_HEIGHT;
        spacing.menu_margin = Margin::same(4);
        spacing.window_margin = Margin::same(12);
        spacing.menu_width = m::MENU_MIN_WIDTH;
        let interaction = &mut style.interaction;
        interaction.tooltip_delay = m::TOOLTIP_DELAY;
        interaction.tooltip_grace_time = m::TOOLTIP_GRACE;
        interaction.selectable_labels = false;
    });
}

fn visuals(p: &Palette) -> Visuals {
    let mut v = if p.dark { Visuals::dark() } else { Visuals::light() };
    // Subtle control fills: the text color over the layer, a little stronger on hover, weaker when pressed
    // (Fluent's "subtle" buttons) – no size change between states, so nothing jitters.
    let control = |t: f32| mix(p.layer, p.text, t);
    let radius = CornerRadius::same(m::RADIUS_CONTROL);
    let text = Stroke::new(1.0, p.text);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.layer;
    w.noninteractive.weak_bg_fill = p.layer;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.divider);
    w.noninteractive.fg_stroke = text;
    w.inactive.bg_fill = control(0.06);
    w.inactive.weak_bg_fill = control(0.06);
    w.inactive.bg_stroke = Stroke::new(1.0, p.divider);
    w.inactive.fg_stroke = text;
    w.hovered.bg_fill = control(0.10);
    w.hovered.weak_bg_fill = control(0.10);
    w.hovered.bg_stroke = Stroke::new(1.0, mix(p.divider, p.text, 0.15));
    w.hovered.fg_stroke = text;
    w.active.bg_fill = control(0.04);
    w.active.weak_bg_fill = control(0.04);
    w.active.bg_stroke = Stroke::new(1.0, p.divider);
    w.active.fg_stroke = Stroke::new(1.0, p.text_secondary);
    w.open = w.hovered;
    for state in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.corner_radius = radius;
        state.expansion = 0.0;
    }

    v.weak_text_color = Some(p.text_tertiary);
    v.selection.bg_fill = p.accent.gamma_multiply(0.45);
    v.selection.stroke = text;
    v.hyperlink_color = p.accent;
    v.faint_bg_color = mix(p.content, p.text, 0.03);
    v.extreme_bg_color = p.content;
    v.text_edit_bg_color = Some(p.content);
    v.code_bg_color = p.popup;
    v.panel_fill = p.layer;
    v.window_fill = p.popup;
    v.window_stroke = Stroke::new(1.0, p.divider);
    v.window_corner_radius = CornerRadius::same(m::RADIUS_OVERLAY);
    v.menu_corner_radius = CornerRadius::same(m::RADIUS_OVERLAY);
    let shadow = Color32::from_black_alpha(if p.dark { 0x60 } else { 0x28 });
    v.window_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: shadow };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 12, spread: 0, color: shadow };
    v.text_cursor.stroke = Stroke::new(1.5, p.text);
    (v.warn_fg_color, v.error_fg_color) = if p.dark {
        (Color32::from_rgb(0xFC, 0xE1, 0x00), Color32::from_rgb(0xFF, 0x99, 0xA4))
    } else {
        (Color32::from_rgb(0x9D, 0x5D, 0x00), Color32::from_rgb(0xC4, 0x2B, 0x1C))
    };
    v
}
