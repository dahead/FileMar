//! The palettes while the interface floats: the theme's own colors with a floating material.

use super::Palette;
use crate::surface::{self, Rise};
use filemar_core::settings::Floating;
use std::cell::RefCell;

/// A theme's palette with the material made for one set of strengths and one step of the rise.
struct Floated {
    theme: &'static Palette,
    floating: Floating,
    rise: Rise,
    palette: &'static Palette,
}

thread_local! {
    /// The palettes made so far. They are handed out as `&'static`, so each new one leaks; one is made per theme and
    /// per change of a strength, which a slider changes only when released, and one per step of the rise between.
    static MADE: RefCell<Vec<Floated>> = const { RefCell::new(Vec::new()) };
}

/// `theme` with the material of `floating`, risen to `rise`: itself while the interface is flat.
pub(super) fn dressed(theme: &'static Palette, floating: Floating, rise: Rise) -> &'static Palette {
    if rise == Rise::DOWN {
        return theme;
    }
    // Sinking, the mode is already off; the steps are the same as on the way up.
    let floating = Floating { on: true, ..floating };
    MADE.with_borrow_mut(|made| {
        if let Some(found) =
            made.iter().find(|f| std::ptr::eq(f.theme, theme) && f.floating == floating && f.rise == rise)
        {
            return found.palette;
        }
        let material = Box::leak(surface::floating(floating, rise));
        let palette = Box::leak(Box::new(Palette { material, ..*theme }));
        made.push(Floated { theme, floating, rise, palette });
        palette
    })
}
