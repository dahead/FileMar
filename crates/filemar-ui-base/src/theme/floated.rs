//! The palettes while the interface floats: the theme's own colors with a floating material.

use super::Palette;
use crate::surface;
use filemar_core::settings::Floating;
use std::cell::RefCell;

/// A theme's palette with the material made for one set of strengths.
struct Floated {
    theme: &'static Palette,
    floating: Floating,
    palette: &'static Palette,
}

thread_local! {
    /// The palettes made so far. They are handed out as `&'static`, so each new one leaks; one is made per theme and
    /// per change of a strength, and a slider changes it only when released.
    static MADE: RefCell<Vec<Floated>> = const { RefCell::new(Vec::new()) };
}

/// `theme` as `floating` says: itself while the mode is off.
pub(super) fn dressed(theme: &'static Palette, floating: Floating) -> &'static Palette {
    if !floating.on {
        return theme;
    }
    MADE.with_borrow_mut(|made| {
        if let Some(found) = made.iter().find(|f| std::ptr::eq(f.theme, theme) && f.floating == floating) {
            return found.palette;
        }
        let material = Box::leak(surface::floating(floating));
        let palette = Box::leak(Box::new(Palette { material, ..*theme }));
        made.push(Floated { theme, floating, palette });
        palette
    })
}
