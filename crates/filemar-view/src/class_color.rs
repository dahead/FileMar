//! The colors of the file classes (`filemar_fs::tree::FileClass`), shared by the views that color files by
//! class (landscape, space, library, calendar), so none of them reaches into another's theme.

use filemar_fs::tree::FileClass;
use filemar_ui_base::color::Brightness;
use gpui::Rgba;

/// The color of every file class on one ground, worked out once for a theme.
#[derive(Clone, Copy, Debug)]
pub struct ClassColors([Rgba; FileClass::ALL.len()]);

impl ClassColors {
    pub fn new(ground: Brightness) -> ClassColors {
        ClassColors(FileClass::ALL.map(|class| class_color(class, ground)))
    }

    /// The color of a file of `class`.
    pub fn of(&self, class: FileClass) -> Rgba {
        // `FileClass::ALL` lists the classes in declaration order.
        self.0[class as usize]
    }
}

/// The color of a file of `class` on a `ground` of this brightness.
pub fn class_color(class: FileClass, ground: Brightness) -> Rgba {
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
    let light = match class {
        FileClass::Other => 0.72,
        _ => ground.dark_or(0.55, 0.6),
    };
    gpui::Rgba::from(gpui::hsla(hue, sat, light, 1.0))
}
