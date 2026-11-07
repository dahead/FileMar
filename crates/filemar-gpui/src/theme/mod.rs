//! Theme system: palettes ([`palettes`]) and sizes/durations ([`metrics`]). "System" follows the window's
//! appearance (light or dark); the named themes pin their palette.

pub mod metrics;
pub mod mono;
pub mod palettes;

use filemar_core::settings::Theme;
use gpui::{Rgba, Window, WindowAppearance};
pub use palettes::Palette;

/// The palette in effect for `window` (System resolves to Light or Dark with the OS).
pub fn palette(theme: Theme, window: &Window) -> &'static Palette {
    palettes::of(theme).unwrap_or(match window.appearance() {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => palettes::dark(),
        WindowAppearance::Light | WindowAppearance::VibrantLight => palettes::light(),
    })
}

/// Linear mix of two colors (`t` = 0 → `a`, 1 → `b`), opaque.
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: 1.0 }
}
