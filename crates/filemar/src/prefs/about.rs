//! About page: name, version and build number with the update (`updates.rs`), platform and renderer.

use super::SettingsDialog;
use super::rows::Rows;
use super::updates::{self, UpdateHost};
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::controls::heading;
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use gpui::{Context, FontWeight, ParentElement as _, Styled as _, div, px};
use std::rc::Rc;

pub fn rows(r: &mut Rows, s: &Settings, renderer: &str, host: Rc<dyn UpdateHost>, cx: &mut Context<SettingsDialog>) {
    let p = r.p;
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
    let platform = Shared::get(cx).platform;
    r.section(t("prefs.version"));
    fact(r, t("prefs.version"), version);
    if !crate::BUILD.is_empty() {
        fact(r, t("prefs.build"), crate::BUILD);
    }
    updates::version_rows(r, s, &host, cx);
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
