//! About page: version, platform and renderer, where the settings live.

use super::SettingsDialog;
use super::rows::Rows;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::button;
use crate::widgets::controls::heading;
use filemar_core::i18n::t;
use filemar_platform::ParentWindow;
use gpui::{Context, FontWeight, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};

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
    let shared = Shared::get(cx);
    let (platform, config_dir) = (shared.platform, shared.config_dir.clone());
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
    r.section(t("prefs.settings_folder"));
    let folder = config_dir.to_string_lossy().into_owned();
    let label = t("prefs.open_settings_folder");
    if r.visible(&[label, &folder]) {
        let open = button("open-config", label, p).on_click(move |_, _, _| {
            let dir = config_dir.clone();
            // Opening may start another program: keep it off the UI thread.
            crate::dialogs::spawn_worker("open-config", move || {
                if let Err(e) = platform.open(&dir, ParentWindow(0)) {
                    crate::notice::error(filemar_core::tf!("common.cannot_open", dir.display(), e));
                }
            });
        });
        r.setting(&folder, "", open);
    }
}
