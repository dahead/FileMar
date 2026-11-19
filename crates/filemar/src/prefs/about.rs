//! About page: name, version, platform and renderer; the updates follow below them (`updates.rs`).

use super::SettingsDialog;
use super::rows::Rows;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::controls::heading;
use filemar_core::i18n::t;
use gpui::{Context, FontWeight, ParentElement as _, Styled as _, div, px};

pub fn rows(r: &mut Rows, renderer: &str, cx: &mut Context<SettingsDialog>) {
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
    for (label, value) in
        [(t("prefs.version"), version), (t("prefs.platform"), platform.name()), (t("prefs.renderer"), renderer)]
    {
        if r.visible(&[label, value]) {
            // Half of the row each, so a long value (the renderer) wraps instead of squeezing the label.
            let value = div().flex_1().min_w_0().text_right().font_weight(FontWeight::SEMIBOLD).child(value.to_owned());
            r.setting(label, "", value);
        }
    }
}
