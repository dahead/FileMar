//! About page: name, version, build number, platform and renderer.

use super::rows::Rows;
use crate::widgets::controls::heading;
use filemar_i18n::t;
use filemar_ui_base::theme::metrics as m;
use gpui::{FontWeight, ParentElement as _, Styled as _, div, px};

/// Build number: commits up to the built one and its short hash, `524 (d78f699)` (empty without git; set by the build
/// script).
const BUILD: &str = env!("FILEMAR_BUILD");

pub(super) fn rows(r: &mut Rows, renderer: &str) {
    let p = r.p();
    let name = filemar_core::APP_NAME;
    let version = filemar_core::VERSION;
    if r.visible(&[name, version, t("prefs.fast_lightweight_file_manager")]) {
        r.add(
            div()
                .flex()
                .flex_col()
                .pb(px(m::SETTINGS_SPACE_M))
                .child(heading(name, m::FONT_HEADING + 6.0))
                .child(div().text_color(p.text_secondary).child(t("prefs.fast_lightweight_file_manager"))),
        );
    }
    let platform = filemar_platform::current();
    r.section(t("prefs.version"));
    fact(r, t("prefs.version"), version);
    if !BUILD.is_empty() {
        fact(r, t("prefs.build"), BUILD);
    }
    fact(r, t("prefs.platform"), platform.name());
    fact(r, t("prefs.renderer"), renderer);
}

/// A label with its value on the right.
fn fact(r: &mut Rows, label: &str, value: &str) {
    if r.visible(&[label, value]) {
        // Half of the row each, so a long value (the renderer) wraps instead of squeezing the label.
        let value = div().flex_1().min_w_0().text_right().font_weight(FontWeight::SEMIBOLD).child(value.to_owned());
        r.setting(label, "", value);
    }
}
