//! Theme system: palettes ([`palettes`]), the looks that draw with them ([`look`]) and sizes/durations ([`metrics`]). "System" follows the window's
//! appearance (light or dark); the named themes pin their palette. The drawn views' themes live with the views.

pub mod look;
pub mod metrics;
pub mod mono;
pub mod palettes;
mod source;
mod tone;

use crate::color::RgbExt as _;
use filemar_core::settings::{InterfaceLook, Theme};
use gpui::{Rgba, Window, WindowAppearance};
pub use palettes::Palette;
pub use source::{chosen, read_settings_with, settings};
pub use tone::Tone;

/// The palette in effect for `window` (System resolves to Light or Dark with the OS), in the look chosen in the
/// settings.
pub fn palette(theme: Theme, window: &Window, cx: &gpui::App) -> &'static Palette {
    let colors = palettes::of(theme, cx).unwrap_or(match window.appearance() {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => palettes::dark(cx),
        WindowAppearance::Light | WindowAppearance::VibrantLight => palettes::light(cx),
    });
    in_look(colors, window.is_window_active(), cx)
}

/// `colors` in the look chosen in the settings, as in a window that is `active`.
pub fn in_look(colors: &'static Palette, active: bool, cx: &gpui::App) -> &'static Palette {
    let Some(appearance) = settings(cx).map(|s| &s.appearance) else { return colors };
    match appearance.look {
        InterfaceLook::Flat => colors,
        InterfaceLook::Aqua => look::Aqua::new(appearance.see_through, active).palette(colors),
        InterfaceLook::Windows8 => look::Windows8::new(active).palette(colors),
        InterfaceLook::MacOs8 => look::MacOs8::new(active).palette(colors),
        InterfaceLook::Windows10 => look::Windows10::new(active).palette(colors),
    }
}

/// Linear mix of two colors (`t` = 0 → `a`, 1 → `b`), opaque.
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: 1.0 }
}

/// Reads the system's accent color on a worker (the registry on Windows) and uses it in the System, Light and Dark
/// themes; every window repaints once it is known. Each call reads it anew, so a changed accent shows.
pub fn load_system_accent(cx: &mut gpui::App) {
    let platform = filemar_platform::current();
    crate::worker::run_app(
        cx,
        "accent",
        move || platform.system().accent_colors(),
        |accent, cx| {
            let Some(accent) = accent.flatten() else { return };
            if palettes::set_system_accent(accent.light.to_rgba(), accent.dark.to_rgba(), cx) {
                cx.refresh_windows();
            }
        },
    );
}

/// The UI font family (from the machine cache, set once at start); `None` = GPUI's default.
static UI_FONT: std::sync::OnceLock<Option<gpui::SharedString>> = std::sync::OnceLock::new();

pub fn set_ui_font(family: Option<&filemar_core::machine::FontFamily>) {
    let _ = UI_FONT.set(family.map(|f| gpui::SharedString::from(f.as_str().to_owned())));
}

pub fn ui_font() -> Option<gpui::SharedString> {
    UI_FONT.get().cloned().flatten()
}
