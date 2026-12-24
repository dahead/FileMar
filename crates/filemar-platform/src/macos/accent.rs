//! The user's accent color, in the shades macOS uses on light and on dark backgrounds.

use crate::types::AccentColors;
use block2::RcBlock;
use filemar_core::folder_colors::Rgb;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{
    NSAppearance, NSAppearanceName, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor, NSColorSpace,
};
use std::cell::Cell;

pub(super) fn accent_colors() -> Option<AccentColors> {
    // SAFETY: constants of the framework.
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    autoreleasepool(|_| Some(AccentColors { light: shade(light)?, dark: shade(dark)? }))
}

/// The accent color as it is drawn in the appearance `name`.
fn shade(name: &NSAppearanceName) -> Option<Rgb> {
    let appearance = NSAppearance::appearanceNamed(name)?;
    let found = Cell::new(None);
    // The accent color is a different one in each appearance: it is settled when it is converted.
    let convert = RcBlock::new(|| {
        found.set(NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()));
    });
    appearance.performAsCurrentDrawingAppearance(&convert);
    let color = found.take()?;
    let channel = |part: f64| (part.clamp(0.0, 1.0) * f64::from(u8::MAX)).round() as u8;
    Some(Rgb(channel(color.redComponent()), channel(color.greenComponent()), channel(color.blueComponent())))
}
