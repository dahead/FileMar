//! UI font lookup through fontconfig's `fc-match` (respects the user's font configuration; ~10 ms, the result is
//! cached in the machine cache by the app).

use filemar_core::machine::{FontFace, FontFamily};
use filemar_fs::path::LocalPath;
use std::process::Command;

/// Iosevka if installed, otherwise the desktop's default sans-serif font.
pub(super) fn ui_font() -> Option<FontFace> {
    match_font("Iosevka:style=Regular")
        .filter(|(_, family)| family.contains("Iosevka"))
        .or_else(|| match_font("sans-serif"))
        .map(|(mut face, family)| {
            // fontconfig lists every name of the family ("Iosevka,Iosevka Extended"); the first one is canonical.
            face.family = FontFamily::new(family.split(',').next().unwrap_or_default());
            face
        })
}

/// `(face, family)` of the best match for a fontconfig `pattern`.
fn match_font(pattern: &str) -> Option<(FontFace, String)> {
    let out = Command::new("fc-match").args(["-f", "%{file}\t%{index}\t%{family}", pattern]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.splitn(3, '\t');
    let path = parts.next().filter(|p| !p.is_empty())?;
    let index = parts.next()?.parse().ok()?;
    let family = parts.next().unwrap_or_default().to_owned();
    Some((FontFace { path: LocalPath::from_system(path), index, family: None }, family))
}

/// The message language from the environment (`LC_ALL`, `LC_MESSAGES`, `LANGUAGE`, `LANG`), e.g. "de_DE.UTF-8".
pub(super) fn ui_language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"]
        .iter()
        .filter_map(|var| std::env::var(var).ok())
        .map(|value| value.split(':').next().unwrap_or("").to_owned())
        .find(|value| !value.is_empty() && value != "C" && value != "POSIX")
        .unwrap_or_default()
}
