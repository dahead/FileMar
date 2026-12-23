//! The font on the papers of the office ([`paper_font`]): a plain, well readable one whatever font the program's own
//! texts have, the first installed family of a list, looked up once per process.

use filemar_ui_base::theme::ui_font;
use gpui::{SharedString, Window};
use std::sync::OnceLock;

/// Best first (Linux and Windows names; missing ones are skipped).
const FAMILIES: [&str; 6] = ["Inter", "Noto Sans", "Segoe UI", "Open Sans", "DejaVu Sans", "Liberation Sans"];

/// Set when the first paper is painted; the same for every window.
static FAMILY: OnceLock<Option<SharedString>> = OnceLock::new();

/// The family for the papers; without any of the list that of the program's texts.
pub(crate) fn paper_font(window: &Window) -> SharedString {
    let family = FAMILY.get_or_init(|| {
        let installed = window.text_system().all_font_names();
        let found = FAMILIES.into_iter().find(|family| installed.iter().any(|name| name.eq_ignore_ascii_case(family)));
        found.map(SharedString::new_static).or_else(ui_font)
    });
    family.clone().unwrap_or_else(|| window.text_style().font_family)
}
