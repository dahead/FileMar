//! Color palettes of all themes. Light/Dark follow Windows 11 (Fluent); the named schemes are filemar's own.

use super::look::{Flat, Look};
use crate::color::Brightness::{self, Dark, Light};
use crate::color::{RgbaExt as _, hex};
use filemar_core::settings::Theme;
use gpui::{App, Rgba};

/// The least contrast of a placeholder to its field.
const PLACEHOLDER_CONTRAST: f32 = 4.5;
/// The least contrast of what is disabled to its ground.
const DISABLED_CONTRAST: f32 = 2.6;
/// The least contrast of a line between entries to its ground.
const DIVIDER_CONTRAST: f32 = 1.3;

#[derive(Clone, Copy)]
pub struct Palette {
    /// How the parts of the interface are drawn in these colors.
    pub look: &'static dyn Look,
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

    /// A field's placeholder: quiet, but to be read.
    pub fn placeholder(&self) -> Rgba {
        self.text_tertiary.legible_on(self.content, PLACEHOLDER_CONTRAST)
    }

    /// Text and icons of what cannot be used now, on `ground`. Dark grounds make the quiet text stand out more than
    /// light ones do, so there it sinks back into them.
    pub fn disabled_on(&self, ground: Rgba) -> Rgba {
        let share = self.brightness.dark_or(0.62, 1.0);
        super::mix(ground, self.text_tertiary, share).legible_on(ground, DISABLED_CONTRAST)
    }

    /// The line between groups of entries on `ground`: the divider, made to show where the two are nearly alike.
    pub fn divider_on(&self, ground: Rgba) -> Rgba {
        self.divider.legible_on(ground, DIVIDER_CONTRAST)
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
        look: &Flat,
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
    // warm carbon grey, amber secondary text, copper dividers, amber accent
    const GRAPHITE: Palette = p(Dark, 0x19171A, 0x232024, 0x1C1A1D, 0x2C292E, 0xEFEAE4, 0xE8B266, 0x8C857F, 0x3A3430, 0xF0A84A, 0x8BCB7F, 0xE8737D);
    // deep ink navy, ice-blue text, periwinkle secondary text, sky-blue accent
    const MIDNIGHT: Palette = p(Dark, 0x080F1E, 0x0E1A30, 0x060C18, 0x152340, 0xCFE6FF, 0x8FB0F0, 0x6377A8, 0x1D2E52, 0x5CB8FF, 0x5FD38D, 0xF2B84B);
    // blue-gray with a teal accent
    const SLATE: Palette = p(Dark, 0x1F282D, 0x273238, 0x222C31, 0x2F3B42, 0xE4EBEE, 0xAAB8BF, 0x7D8D95, 0x35434A, 0x2BB3A3, 0x9BD45F, 0xF0B44C);
    // warm paper with a terracotta accent
    const SAND: Palette = p(Light, 0xE9E2D6, 0xF2EDE4, 0xFBF9F5, 0xFFFDF9, 0x2B2520, 0x5E554C, 0x8A8076, 0xDDD4C6, 0xB0532C, 0x3F7D3A, 0x7A5AA6);
    // herb-garden green ground, forest-green text and secondary text, forest accent
    const SAGE: Palette = p(Light, 0xC7DBCB, 0xDDEBDF, 0xF3F9F3, 0xFBFEFB, 0x0F2A1A, 0x2F6640, 0x6A8A72, 0xB3CEB8, 0x2D7A57, 0x1F6FB2, 0x9D5D00);
    // red-black night, coral text, cyan secondary text, signal-yellow accent (deep enough that coral text stays legible
    // on the selection tint)
    const CYBERPUNK: Palette = p(Dark, 0x140507, 0x1E070B, 0x0E0305, 0x2A0A10, 0xFF8A7A, 0x4FE6F0, 0xA8483F, 0x5A1520, 0xF0D000, 0x3DF58A, 0xFF9F1C);
    // dark navy blue with neon-yellow accent and secondary text
    const NEON: Palette = p(Dark, 0x0A1033, 0x0F1A4A, 0x070C27, 0x16246A, 0xEAF0FF, 0xDDEB3C, 0x7C8CC8, 0x23358C, 0xF2FF00, 0x39FF88, 0xFF8C1A);
    // purple night sky, hot-pink accent, aqua secondary text
    const MIAMI: Palette = p(Dark, 0x2A0E45, 0x35125A, 0x1E0933, 0x431A70, 0xFFE9F6, 0x5CE6EA, 0xB487D0, 0x5E2A8A, 0xFF2E97, 0x5CFF9D, 0xFFB347);
    // night-watch black with a cold blue-grey cast, signal-yellow text, steel-grey secondary, gold accent
    const GOTHAM: Palette = p(Dark, 0x101318, 0x171B22, 0x0B0D11, 0x1F242D, 0xFFD83D, 0x9EADC2, 0x6C7889, 0x2A303B, 0xF5B700, 0x7FD99A, 0xFF7A59);
    // green phosphor terminal: green-black glass, glowing green text, lime accent
    const PHOSPHOR: Palette = p(Dark, 0x03140A, 0x06200F, 0x010D05, 0x0A2C16, 0x4BFF7A, 0x2DC75A, 0x1E8A41, 0x0E3D1F, 0xB8FF4D, 0x5CE1FF, 0xFFB000);
    // drafting sheet: saturated blueprint blue, white chalk text, pale cyan lines, yellow marker accent
    const BLUEPRINT: Palette = p(Dark, 0x0E3466, 0x123E78, 0x0F3A70, 0x1A4A8A, 0xF4F8FF, 0xB4D8FF, 0x85AEDD, 0x3F6DAE, 0xFFD24A, 0x8DF5B5, 0xFF9E8C);
    // deep pine green, parchment text, ochre secondary text, moss accent
    const FOREST: Palette = p(Dark, 0x0E1C15, 0x15271D, 0x0A1610, 0x1C3226, 0xEFE8D2, 0xD4AE6A, 0x8A9A80, 0x284232, 0xB5E36B, 0x6FD8CB, 0xF2A65A);
    // roasted brown, latte-cream text, caramel secondary text, mint accent
    const ESPRESSO: Palette = p(Dark, 0x1E1410, 0x291C16, 0x170F0C, 0x34241C, 0xF5E6D3, 0xE0A270, 0xA08A78, 0x3E2C22, 0x86E0C8, 0xB5D96A, 0xF2C14E);
    // deep-sea teal black, aqua text, glowing blue secondary text, coral accent
    const ABYSS: Palette = p(Dark, 0x021A1F, 0x05242A, 0x011317, 0x0A2F37, 0x9FFFE8, 0x6FB8FF, 0x4F8A8E, 0x0F3D45, 0xFF8A70, 0xC2F25C, 0xFFD166);
    // evening sky: indigo blue, warm cloud-white text, sunset-peach secondary text, sky-blue accent
    const DUSK: Palette = p(Dark, 0x1A2456, 0x222E66, 0x141C47, 0x2A3876, 0xF8EEE6, 0xFFB48A, 0x8D93C4, 0x34418A, 0x7FD3FF, 0x8BE08F, 0xFFD166);
    // high contrast: pure black, white text, cyan secondary text, bright lines, yellow accent
    const CONTRAST: Palette = p(Dark, 0x0D0D0D, 0x141414, 0x000000, 0x1C1C1C, 0xFFFFFF, 0x3DE8FF, 0x9A9A9A, 0xE0E0E0, 0xFFFF00, 0x3FF23F, 0xFF9A1F);
    // printed page: warm off-white, black type, hard black lines, red stamp accent
    const INK: Palette = p(Light, 0xE4E0D4, 0xEFECE3, 0xFAF8F2, 0xFFFFFF, 0x0A0A0A, 0x383838, 0x6E6B63, 0x1A1A1A, 0xC8102E, 0x1B6E2A, 0x1F4FB5);
    // pink paper, plum text, berry secondary text, magenta accent
    const ROSE: Palette = p(Light, 0xF5C9D8, 0xFADBE6, 0xFFF0F5, 0xFFF8FB, 0x3A0D24, 0x8A2557, 0xA0657F, 0xE8AFC4, 0xB0175A, 0x1E7A4C, 0x8A5A00);
    // lemon paper: bold yellow bars, black-brown text, olive secondary text, cobalt accent
    const CITRUS: Palette = p(Light, 0xF2D52E, 0xFBE772, 0xFFF9D6, 0xFFFDEB, 0x1A1600, 0x5A4A00, 0x7E733C, 0xD8C24A, 0x1D3FAE, 0x2B7A1D, 0xB0361A);
    // orange peel: bold orange bars, dark brown text, rust secondary text, petrol accent
    const ORANGE: Palette = p(Light, 0xF7A04A, 0xFFC285, 0xFFF4E8, 0xFFFAF4, 0x241000, 0x7A3500, 0x94673F, 0xE9A66A, 0x0A6B75, 0x2B7A1D, 0x8A2BA0);
    // raspberry: fruity red bars, near-black wine text, deep raspberry secondary text and accent
    const RASPBERRY: Palette = p(Light, 0xF2848F, 0xF8A9B1, 0xFFF1F2, 0xFFF8F8, 0x1C0005, 0x9A0C2C, 0x9C5E68, 0xE3909A, 0xB0003A, 0x1F7A3A, 0x7A4A00);
    // tropical lagoon: turquoise ground, deep-teal text, sea-green secondary text, coral accent
    const LAGOON: Palette = p(Light, 0xA6DFD8, 0xC7EEE9, 0xEDFAF8, 0xF8FFFE, 0x06302C, 0x0F6A62, 0x4E8A84, 0x8ECFC6, 0xC2412A, 0x2D7A1E, 0x6B3FA0);
    // daytime sky: light-blue bars, cloud-white list, navy text, sky-blue secondary text, strong blue accent
    const SKY: Palette = p(Light, 0xA9D3F5, 0xC8E5FB, 0xF2F9FF, 0xFBFDFF, 0x0A2540, 0x1D5A8E, 0x5F7F9C, 0x98C3E6, 0x0E5BD8, 0x2B7A1D, 0xA3520B);
    // lavender paper, ink-violet text, purple secondary text, royal-violet accent
    const LILAC: Palette = p(Light, 0xD7CBF0, 0xE5DCF7, 0xF7F3FD, 0xFFFFFF, 0x221438, 0x5B3E8F, 0x85779F, 0xCBBDE8, 0x6A2FC2, 0x1E7A4A, 0xA3520B);
    // glowing charcoal: brown-black, ember-orange text, ash secondary text, red-orange accent
    const EMBER: Palette = p(Dark, 0x1A100C, 0x241510, 0x120B08, 0x2E1B14, 0xFF9A5C, 0xC9B3A6, 0x8E6E60, 0x3A2219, 0xFF6A3D, 0x9BD86A, 0xFFD166);
    // wine cellar: deep wine red, cream text, gold secondary text, rosé accent
    const BORDEAUX: Palette = p(Dark, 0x2A0A14, 0x35101B, 0x1F070F, 0x401522, 0xF3E3C8, 0xD9B26A, 0xA07A80, 0x55202F, 0xF28DA6, 0x9BD86A, 0xFFB347);
    // calm plum violet without neon, lavender-white text, gold secondary text, lilac accent
    const AUBERGINE: Palette = p(Dark, 0x241330, 0x2D1A3C, 0x1B0E25, 0x362047, 0xEDE3F5, 0xE8C25C, 0x9A86AE, 0x45305A, 0xB89BFF, 0x8BE08F, 0xFF9E7A);
    // amber terminal: brown-black glass, amber text, dimmer amber secondary text
    const AMBER: Palette = p(Dark, 0x140C02, 0x1E1304, 0x0D0801, 0x281A06, 0xFFB000, 0xD98A00, 0x8A5C10, 0x3A2508, 0xFFD966, 0x9BE36B, 0xFF6B4A);
    // northern lights: cold night grey, polar-green text, violet secondary text, ice-blue accent
    const AURORA: Palette = p(Dark, 0x0E1418, 0x141C22, 0x0A1014, 0x1A242C, 0x9CF5C8, 0xC3A6FF, 0x6E8590, 0x22303A, 0x7FF0FF, 0x6CE08A, 0xFFD166);
    // earthy khaki: dark olive, sand text, khaki secondary text, brass accent
    const OLIVE: Palette = p(Dark, 0x22241A, 0x2B2E20, 0x1B1D14, 0x343826, 0xE9DFC0, 0xB8C07A, 0x8A8C70, 0x3E4230, 0xE0B04A, 0x8FD98A, 0xFF8C5A);
    // industrial: mid-grey ground instead of white, near-black text, signal-orange accent
    const CONCRETE: Palette = p(Light, 0xB8BCC0, 0xCDD0D3, 0xE6E8EA, 0xF2F3F4, 0x1A1C1E, 0x44494E, 0x6A7076, 0xA5AAAF, 0xC2410C, 0x2B7A1D, 0x1F4FB5);
    // old handheld screen: pea-green surfaces in a few greens, dark green text, almost one colour
    const LCD: Palette = p(Light, 0xA6BE48, 0xB8CF5E, 0xCCDE96, 0xD8E7AA, 0x0A200A, 0x24481A, 0x4A6A2E, 0x8FA944, 0x1F3F12, 0x0E5A8A, 0x8A3A00);
    // e-ink: black, white and grey only, black accent; only success and caution keep a muted colour
    const GRAYSCALE: Palette = p(Light, 0xD6D6D6, 0xE4E4E4, 0xF5F5F5, 0xFFFFFF, 0x111111, 0x444444, 0x777777, 0xBDBDBD, 0x222222, 0x2F6B3A, 0x8A5A00);
    // mediterranean: clay-red bars, dark brown text, brick secondary text, deep blue accent
    const TERRACOTTA: Palette = p(Light, 0xE3967A, 0xEDB49C, 0xFBF1EA, 0xFFF8F3, 0x2A1208, 0x7A2E10, 0x9A7060, 0xD99A80, 0x1F4F8A, 0x2B7A1D, 0x7A4A9A);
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
        Theme::Gotham => &Palette::GOTHAM,
        Theme::Phosphor => &Palette::PHOSPHOR,
        Theme::Blueprint => &Palette::BLUEPRINT,
        Theme::Forest => &Palette::FOREST,
        Theme::Espresso => &Palette::ESPRESSO,
        Theme::Abyss => &Palette::ABYSS,
        Theme::Dusk => &Palette::DUSK,
        Theme::Contrast => &Palette::CONTRAST,
        Theme::Ink => &Palette::INK,
        Theme::Rose => &Palette::ROSE,
        Theme::Citrus => &Palette::CITRUS,
        Theme::Orange => &Palette::ORANGE,
        Theme::Raspberry => &Palette::RASPBERRY,
        Theme::Lagoon => &Palette::LAGOON,
        Theme::Sky => &Palette::SKY,
        Theme::Lilac => &Palette::LILAC,
        Theme::Ember => &Palette::EMBER,
        Theme::Bordeaux => &Palette::BORDEAUX,
        Theme::Aubergine => &Palette::AUBERGINE,
        Theme::Amber => &Palette::AMBER,
        Theme::Aurora => &Palette::AURORA,
        Theme::Olive => &Palette::OLIVE,
        Theme::Concrete => &Palette::CONCRETE,
        Theme::Lcd => &Palette::LCD,
        Theme::Grayscale => &Palette::GRAYSCALE,
        Theme::Terracotta => &Palette::TERRACOTTA,
    })
}
