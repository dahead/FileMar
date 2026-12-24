//! The monospace font (text previews, terminals): the first installed family of a list of common ones, looked up
//! once per process (the font list is read the first time a preview or terminal is drawn).

use gpui::{Font, SharedString, Window, font};
use std::sync::OnceLock;

/// Preferred monospace families, best first (Linux, macOS and Windows names; missing ones are skipped).
const CANDIDATES: &[&str] = &[
    "Cascadia Mono",
    "Iosevka Term",
    "Iosevka",
    "JetBrains Mono",
    "DejaVu Sans Mono",
    "Noto Sans Mono",
    "Liberation Mono",
    "Ubuntu Mono",
    "Menlo",
    "Consolas",
    "Courier New",
    "monospace",
];

/// Set by the first draw of monospace text (the font list is read then, not at the start); the same for every window.
static FAMILY: OnceLock<SharedString> = OnceLock::new();

/// The monospace font for `window`'s text system.
pub fn mono_font(window: &Window) -> Font {
    let family = FAMILY.get_or_init(|| {
        let installed = window.text_system().all_font_names();
        let found = CANDIDATES.iter().find(|c| installed.iter().any(|f| f.eq_ignore_ascii_case(c)));
        SharedString::new_static(found.copied().unwrap_or("monospace"))
    });
    font(family.clone())
}
