//! Terminal colors: the 16 ANSI colors for dark and light themes, the xterm 256-color cube, and default
//! foreground/background from the app palette (so the terminal sits in the theme like the file list).

use crate::theme::{self, Palette};
use egui::Color32;
use filemar_core::terminal::{Cell, Color, attrs};

const fn c(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Windows Terminal's "Campbell" scheme, readable on dark backgrounds.
const ANSI_DARK: [Color32; 16] = [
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
const ANSI_LIGHT: [Color32; 16] = [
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

pub struct Colors {
    pub fg: Color32,
    pub bg: Color32,
    pub cursor: Color32,
    pub selection: Color32,
    ansi: &'static [Color32; 16],
    /// Identity of the palette: cached rows are rebuilt when it changes.
    pub key: usize,
}

impl Colors {
    pub fn new(p: &'static Palette) -> Colors {
        Colors {
            fg: p.text,
            bg: p.content,
            cursor: p.text,
            selection: p.accent.gamma_multiply(if p.dark { 0.55 } else { 0.35 }),
            ansi: if p.dark { &ANSI_DARK } else { &ANSI_LIGHT },
            key: p as *const Palette as usize,
        }
    }

    fn indexed(&self, i: u8) -> Color32 {
        match i {
            0..=15 => self.ansi[i as usize],
            16..=231 => {
                let i = i - 16;
                let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                Color32::from_rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
            }
            _ => {
                let v = 8 + (i - 232) * 10;
                Color32::from_rgb(v, v, v)
            }
        }
    }

    /// Foreground and background of a cell after bold-as-bright, inverse, dim and hidden.
    pub fn resolve(&self, cell: &Cell) -> (Color32, Color32) {
        let bold = cell.attrs & attrs::BOLD != 0;
        let mut fg = match cell.fg {
            Color::Default => self.fg,
            Color::Indexed(i) if bold && i < 8 => self.indexed(i + 8),
            Color::Indexed(i) => self.indexed(i),
            Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        };
        let mut bg = match cell.bg {
            Color::Default => self.bg,
            Color::Indexed(i) => self.indexed(i),
            Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        };
        if cell.attrs & attrs::INVERSE != 0 {
            std::mem::swap(&mut fg, &mut bg);
        }
        if cell.attrs & attrs::DIM != 0 {
            fg = theme::mix(fg, bg, 0.4);
        }
        if cell.attrs & attrs::HIDDEN != 0 {
            fg = bg;
        }
        (fg, bg)
    }
}
