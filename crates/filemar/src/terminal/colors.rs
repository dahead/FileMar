//! Terminal colors: the 16 ANSI colors for dark and light themes, the xterm 256-color cube, and default
//! foreground/background from the app palette (so the terminal sits in the theme like the file list).

use filemar_term::{Cell, Color};
use filemar_ui_base::theme::palettes::c;
use filemar_ui_base::theme::{self, Palette};
use gpui::Rgba;

/// Windows Terminal's "Campbell" scheme, readable on dark backgrounds.
const ANSI_DARK: [Rgba; 16] = [
    c(0x0C0C0C),
    c(0xC50F1F),
    c(0x13A10E),
    c(0xC19C00),
    c(0x0037DA),
    c(0x881798),
    c(0x3A96DD),
    c(0xCCCCCC),
    c(0x767676),
    c(0xE74856),
    c(0x16C60C),
    c(0xF9F1A5),
    c(0x3B78FF),
    c(0xB4009E),
    c(0x61D6D6),
    c(0xF2F2F2),
];

/// Darker variants for light backgrounds ("One Half Light").
const ANSI_LIGHT: [Rgba; 16] = [
    c(0x383A42),
    c(0xE45649),
    c(0x50A14F),
    c(0xA0700E),
    c(0x0184BC),
    c(0xA626A4),
    c(0x0997B3),
    c(0xA0A1A7),
    c(0x4F525D),
    c(0xDF6C75),
    c(0x2E8B57),
    c(0x986801),
    c(0x2F6FD0),
    c(0xC577DD),
    c(0x0E7C86),
    c(0x2A2C33),
];

/// A terminal's colors as computed from the palette in [`Colors::new`] (a plain record).
pub(super) struct Colors {
    pub(super) fg: Rgba,
    pub(super) bg: Rgba,
    pub(super) cursor: Rgba,
    pub(super) selection: Rgba,
    /// The 16 ANSI colors for the palette's brightness.
    pub(super) ansi: &'static [Rgba; 16],
    /// Identity of the palette: cached rows are rebuilt when it changes.
    pub(super) key: usize,
}

fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba { r: f32::from(r) / 255.0, g: f32::from(g) / 255.0, b: f32::from(b) / 255.0, a: 1.0 }
}

impl Colors {
    pub(super) fn new(p: &'static Palette) -> Colors {
        let mut selection = p.accent;
        selection.a = if p.dark { 0.55 } else { 0.35 };
        Colors {
            fg: p.text,
            bg: p.content,
            cursor: p.text,
            selection,
            ansi: if p.dark { &ANSI_DARK } else { &ANSI_LIGHT },
            key: p as *const Palette as usize,
        }
    }

    fn indexed(&self, i: u8) -> Rgba {
        match i {
            0..=15 => self.ansi[i as usize],
            16..=231 => {
                let i = i - 16;
                let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
            }
            _ => {
                let v = 8 + (i - 232) * 10;
                rgb(v, v, v)
            }
        }
    }

    /// Foreground and background of a cell after bold-as-bright, inverse, dim and hidden.
    pub(super) fn resolve(&self, cell: &Cell) -> (Rgba, Rgba) {
        let bold = cell.attrs & Cell::BOLD != 0;
        let mut fg = match cell.fg {
            Color::Default => self.fg,
            Color::Indexed(i) if bold && i < 8 => self.indexed(i + 8),
            Color::Indexed(i) => self.indexed(i),
            Color::Rgb(r, g, b) => rgb(r, g, b),
        };
        let mut bg = match cell.bg {
            Color::Default => self.bg,
            Color::Indexed(i) => self.indexed(i),
            Color::Rgb(r, g, b) => rgb(r, g, b),
        };
        if cell.attrs & Cell::INVERSE != 0 {
            std::mem::swap(&mut fg, &mut bg);
        }
        if cell.attrs & Cell::DIM != 0 {
            fg = theme::mix(fg, bg, 0.4);
        }
        if cell.attrs & Cell::HIDDEN != 0 {
            fg = bg;
        }
        (fg, bg)
    }
}
