//! Color palettes of all themes. Light/Dark follow Windows 11 (Fluent); the named schemes are filemar's own.

use crate::color::Brightness::{self, Dark, Light};
use crate::color::hex;
use filemar_core::settings::Theme;
use gpui::{App, Rgba};

pub struct Palette {
    pub brightness: Brightness,
    /// Title bar / tab strip.
    pub window: Rgba,
    /// Toolbar, sidebar, menu bar, status bar.
    pub layer: Rgba,
    /// File list, text fields.
    pub content: Rgba,
    /// Menus, drop-downs, tooltips, dialogs.
    pub popup: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    /// Placeholders, disabled text.
    pub text_tertiary: Rgba,
    pub divider: Rgba,
    pub accent: Rgba,
    /// Something added or in order (compare: only on this side); clearly apart from the accent.
    pub success: Rgba,
    /// Something to look at (compare: same time, other size); clearly apart from the accent and `success`.
    pub caution: Rgba,
}

impl Palette {
    /// The tint behind selected text and selected entries: the accent, see-through.
    pub fn selection_tint(&self) -> Rgba {
        Rgba { a: 0.35, ..self.accent }
    }

    /// Text and icons on an accent fill.
    pub fn on_accent(&self) -> Rgba {
        self.brightness.dark_or(gpui::black(), gpui::white()).into()
    }
}

#[expect(clippy::too_many_arguments, reason = "one argument per palette field keeps the theme table one row per theme")]
#[rustfmt::skip]
const fn p(brightness: Brightness, window: u32, layer: u32, content: u32, popup: u32, text: u32, text2: u32, text3: u32,
           divider: u32, accent: u32, success: u32, caution: u32) -> Palette {
    Palette {
        brightness,
        window: hex(window), layer: hex(layer), content: hex(content), popup: hex(popup), text: hex(text),
        text_secondary: hex(text2), text_tertiary: hex(text3), divider: hex(divider), accent: hex(accent),
        success: hex(success), caution: hex(caution),
    }
}

#[rustfmt::skip]
impl Palette {
    // Columns: brightness, window, layer, content, popup, text, secondary, tertiary, divider, accent, success, caution.
    // Windows 11 light / dark (Explorer look).
    pub const LIGHT: Palette = p(Light, 0xF3F3F3, 0xF9F9F9, 0xFFFFFF, 0xF9F9F9, 0x1B1B1B, 0x5F5F5F, 0x8A8A8A, 0xE5E5E5, 0x005FB8, 0x0F7B0F, 0x9D5D00);
    const DARK: Palette = p(Dark, 0x1F1F1F, 0x272727, 0x191919, 0x2C2C2C, 0xFFFFFF, 0xCFCFCF, 0x9D9D9D, 0x333333, 0x4CC2FF, 0x6CCB5F, 0xE0A030);
    // neutral charcoal with an amber accent
    const GRAPHITE: Palette = p(Dark, 0x18181A, 0x222225, 0x1C1C1F, 0x2A2A2E, 0xECECEE, 0xB4B4BA, 0x86868E, 0x34343A, 0xE8A33D, 0x7BC47F, 0xE06C75);
    // deep navy with a sky-blue accent
    const MIDNIGHT: Palette = p(Dark, 0x0D1420, 0x141E2E, 0x101927, 0x1B2739, 0xE3EAF4, 0xA7B4C8, 0x7686A0, 0x24324A, 0x4AA8FF, 0x5FD38D, 0xF2B84B);
    // blue-gray with a teal accent
    const SLATE: Palette = p(Dark, 0x1F282D, 0x273238, 0x222C31, 0x2F3B42, 0xE4EBEE, 0xAAB8BF, 0x7D8D95, 0x35434A, 0x2BB3A3, 0x9BD45F, 0xF0B44C);
    // warm paper with a terracotta accent
    const SAND: Palette = p(Light, 0xE9E2D6, 0xF2EDE4, 0xFBF9F5, 0xFFFDF9, 0x2B2520, 0x5E554C, 0x8A8076, 0xDDD4C6, 0xB0532C, 0x3F7D3A, 0x7A5AA6);
    // cool green-gray with a forest accent
    const SAGE: Palette = p(Light, 0xDCE5DF, 0xE9EFEB, 0xF8FAF8, 0xFFFFFF, 0x1C2822, 0x4D5C54, 0x7A8880, 0xCCD8D0, 0x2D7A57, 0x1F6FB2, 0x9D5D00);
    // red-black night, coral-red text, cyan secondary text, signal-yellow accent
    const CYBERPUNK: Palette = p(Dark, 0x140507, 0x1E070B, 0x0E0305, 0x2A0A10, 0xFF7066, 0x4FE6F0, 0xA8483F, 0x5A1520, 0xFCEE0A, 0x3DF58A, 0xFF9F1C);
    // dark navy blue with neon-yellow accent and secondary text
    const NEON: Palette = p(Dark, 0x0A1033, 0x0F1A4A, 0x070C27, 0x16246A, 0xEAF0FF, 0xDDEB3C, 0x7C8CC8, 0x23358C, 0xF2FF00, 0x39FF88, 0xFF8C1A);
    // purple night sky, hot-pink accent, aqua secondary text
    const MIAMI: Palette = p(Dark, 0x2A0E45, 0x35125A, 0x1E0933, 0x431A70, 0xFFE9F6, 0x5CE6EA, 0xB487D0, 0x5E2A8A, 0xFF2E97, 0x5CFF9D, 0xFFB347);
}

/// Windows 11 light and dark with the system's accent color, an app global set by
/// [`crate::theme::load_system_accent`] each time it reads the accent (absent until then: the constants apply).
/// The palettes are handed out as `&'static`, so each change leaks one pair; the accent changes seldom.
pub struct SystemAccent(&'static [Palette; 2]);

impl gpui::Global for SystemAccent {}

/// Uses the system's accent color (`light` on light backgrounds, `dark` on dark ones) in the System, Light and
/// Dark themes; returns whether it changed.
pub fn set_system_accent(light: Rgba, dark: Rgba, cx: &mut App) -> bool {
    if cx.try_global::<SystemAccent>().is_some_and(|a| a.0[0].accent == light && a.0[1].accent == dark) {
        return false;
    }
    let pair =
        Box::leak(Box::new([Palette { accent: light, ..Palette::LIGHT }, Palette { accent: dark, ..Palette::DARK }]));
    cx.set_global(SystemAccent(pair));
    true
}

/// Windows 11 light (with the system accent once known).
pub fn light(cx: &App) -> &'static Palette {
    cx.try_global::<SystemAccent>().map_or(&Palette::LIGHT, |a| &a.0[0])
}

/// Windows 11 dark (with the system accent once known).
pub fn dark(cx: &App) -> &'static Palette {
    cx.try_global::<SystemAccent>().map_or(&Palette::DARK, |a| &a.0[1])
}

/// The palette of a named theme; `None` for System (it follows the OS between [`light`] and [`dark`]).
pub fn of(theme: Theme, cx: &App) -> Option<&'static Palette> {
    Some(match theme {
        Theme::System => return None,
        Theme::Light => light(cx),
        Theme::Dark => dark(cx),
        Theme::Graphite => &Palette::GRAPHITE,
        Theme::Midnight => &Palette::MIDNIGHT,
        Theme::Slate => &Palette::SLATE,
        Theme::Sand => &Palette::SAND,
        Theme::Sage => &Palette::SAGE,
        Theme::Cyberpunk => &Palette::CYBERPUNK,
        Theme::Neon => &Palette::NEON,
        Theme::Miami => &Palette::MIAMI,
    })
}
