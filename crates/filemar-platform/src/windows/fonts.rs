//! UI font: Segoe UI Variable (Windows 11), Segoe UI on older systems.

use filemar_core::machine::FontFace;
use std::path::PathBuf;

pub fn ui_font() -> Option<FontFace> {
    let fonts = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    ["SegUIVar.ttf", "segoeui.ttf"]
        .iter()
        .map(|name| fonts.join(name))
        .find(|path| path.is_file())
        .map(|path| FontFace { path: path.to_string_lossy().into_owned(), index: 0 })
}
