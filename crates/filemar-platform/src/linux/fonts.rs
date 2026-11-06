//! UI font lookup through fontconfig's `fc-match` (respects the user's font configuration; ~10 ms, the result is
//! cached in the machine cache by the app).

use filemar_core::machine::FontFace;
use std::process::Command;

/// Iosevka if installed, otherwise the desktop's default sans-serif font.
pub fn ui_font() -> Option<FontFace> {
    match_font("Iosevka:style=Regular")
        .filter(|(_, family)| family.contains("Iosevka"))
        .or_else(|| match_font("sans-serif"))
        .map(|(face, _)| face)
}

/// `(face, family)` of the best match for a fontconfig `pattern`.
fn match_font(pattern: &str) -> Option<(FontFace, String)> {
    let out = Command::new("fc-match").args(["-f", "%{file}\t%{index}\t%{family}", pattern]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.splitn(3, '\t');
    let path = parts.next()?.to_owned();
    let index = parts.next()?.parse().ok()?;
    let family = parts.next().unwrap_or_default().to_owned();
    (!path.is_empty()).then_some((FontFace { path, index }, family))
}
