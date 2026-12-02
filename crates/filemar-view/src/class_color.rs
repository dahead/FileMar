//! The colors of the file classes (`filemar_scenes::scape::FileClass`), shared by the views that color files by
//! class (landscape, space, library, calendar), so none of them reaches into another's theme.

use filemar_scenes::scape::FileClass;
use gpui::Rgba;

/// The colors of every file class (`FileClass::ALL`'s order) on a dark ground (`dark`) or a light one.
pub fn class_colors(dark: bool) -> [Rgba; FileClass::ALL.len()] {
    FileClass::ALL.map(|class| class_color(class, dark))
}

/// The color of a file of `class` (`dark`: on a dark ground).
pub fn class_color(class: FileClass, dark: bool) -> Rgba {
    let (hue, sat) = match class {
        FileClass::Code => (0.6, 0.65),
        FileClass::Document => (0.13, 0.7),
        FileClass::Image => (0.36, 0.55),
        FileClass::Audio => (0.47, 0.6),
        FileClass::Video => (0.92, 0.55),
        FileClass::Archive => (0.02, 0.65),
        FileClass::Binary => (0.78, 0.45),
        FileClass::Other => (0.09, 0.18),
    };
    // Others are pale, so they stand apart from the bluish platforms.
    let light = if class == FileClass::Other {
        0.72
    } else if dark {
        0.55
    } else {
        0.6
    };
    gpui::Rgba::from(gpui::hsla(hue, sat, light, 1.0))
}
