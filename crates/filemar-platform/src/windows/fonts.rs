//! UI font: Segoe UI Variable (Windows 11), Segoe UI on older systems.

use filemar_core::machine::{FontFace, FontFamily};
use std::path::PathBuf;

pub(super) fn ui_font() -> Option<FontFace> {
    let fonts = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    [("SegUIVar.ttf", "Segoe UI Variable"), ("segoeui.ttf", "Segoe UI")]
        .iter()
        .map(|(name, family)| (fonts.join(name), family))
        .find(|(path, _)| path.is_file())
        .map(|(path, family)| FontFace {
            path: filemar_fs::path::LocalPath::from_system(path),
            index: 0,
            family: FontFamily::new(family),
        })
}

/// The Windows display language, e.g. "de-DE".
pub(super) fn ui_language() -> String {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut name = [0u16; 85];
    // SAFETY: plain calls; the buffer outlives the call and its length is passed along.
    let len = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut name), 0) };
    let len = usize::try_from(len).unwrap_or(0).saturating_sub(1).min(name.len());
    String::from_utf16_lossy(&name[..len])
}

/// The accent palette of Windows (`AccentPalette`: eight RGBA shades from lightest to darkest). Windows 11 uses
/// "dark 1" (index 4) on light backgrounds and "light 2" (index 1) on dark ones.
pub(super) fn accent_colors() -> Option<crate::types::AccentColors> {
    let palette =
        super::registry::user_binary(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent", "AccentPalette")?;
    let shade = |i: usize| palette.get(i * 4..i * 4 + 3).map(|c| filemar_core::folder_colors::Rgb(c[0], c[1], c[2]));
    Some(crate::types::AccentColors { light: shade(4)?, dark: shade(1)? })
}
