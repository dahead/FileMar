//! Theme system: palettes ([`palettes`]) and sizes/durations ([`metrics`]). "System" follows the window's
//! appearance (light or dark); the named themes pin their palette.
#![allow(clippy::partial_pub_fields, reason = "migrated in M5")]

pub(crate) mod calendar;
pub(crate) mod fps;
pub(crate) mod library;
pub(crate) mod metrics;
pub(crate) mod metro;
pub(crate) mod mono;
pub(crate) mod palettes;
pub(crate) mod plat;
pub(crate) mod scape;
mod source;
pub(crate) mod space;
pub(crate) mod timeline;

use filemar_core::settings::Theme;
use gpui::{Rgba, Window, WindowAppearance};
pub(crate) use palettes::Palette;
pub(crate) use source::{chosen, read_settings_with, settings};

/// The palette in effect for `window` (System resolves to Light or Dark with the OS).
pub(crate) fn palette(theme: Theme, window: &Window) -> &'static Palette {
    palettes::of(theme).unwrap_or(match window.appearance() {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => palettes::dark(),
        WindowAppearance::Light | WindowAppearance::VibrantLight => palettes::light(),
    })
}

/// A folder/group color of `filemar_core::folder_colors` as a GPUI color.
pub(crate) fn rgb(c: filemar_core::folder_colors::Rgb) -> Rgba {
    palettes::c((u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2))
}

/// Linear mix of two colors (`t` = 0 → `a`, 1 → `b`), opaque.
pub(crate) fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: 1.0 }
}

/// Reads the system's accent color on a worker (the registry on Windows) and uses it in the System, Light and Dark
/// themes; every window repaints once it is known.
pub(crate) fn load_system_accent(cx: &mut gpui::App) {
    let platform = filemar_platform::current();
    crate::worker::run_app(
        cx,
        "accent",
        move || platform.system().accent_colors(),
        |accent, cx| {
            let Some(accent) = accent.flatten() else { return };
            let rgb = |c: [u8; 3]| palettes::c(u32::from(c[0]) << 16 | u32::from(c[1]) << 8 | u32::from(c[2]));
            if palettes::set_system_accent(rgb(accent.light), rgb(accent.dark)) {
                cx.refresh_windows();
            }
        },
    );
}

/// The UI font family (from the machine cache, set once at start); `None` = GPUI's default.
static UI_FONT: std::sync::OnceLock<Option<gpui::SharedString>> = std::sync::OnceLock::new();

pub(crate) fn set_ui_font(family: Option<String>) {
    let _ = UI_FONT.set(family.map(gpui::SharedString::from));
}

pub(crate) fn ui_font() -> Option<gpui::SharedString> {
    UI_FONT.get().cloned().flatten()
}
