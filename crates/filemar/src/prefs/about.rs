//! About page: version, platform and renderer, where the settings live.

use super::SettingsDialog;
use super::rows::Rows;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::button;
use crate::widgets::controls::{heading, label_column};
use filemar_core::i18n::t;
use filemar_platform::ParentWindow;
use gpui::{Context, FontWeight, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};

pub fn rows(r: &mut Rows, renderer: &str, cx: &mut Context<SettingsDialog>) {
    let p = r.p;
    let name = filemar_core::APP_NAME;
    let version = filemar_core::VERSION;
    if r.visible(&[name, version, t("Fast, lightweight file manager")]) {
        r.add(
            div()
                .flex()
                .flex_col()
                .pb(px(12.0))
                .child(heading(name, m::FONT_HEADING + 6.0))
                .child(div().text_color(p.text_secondary).child(t("Fast, lightweight file manager"))),
        );
    }
    let shared = Shared::get(cx);
    let (platform, config_dir) = (shared.platform, shared.config_dir.clone());
    r.section(t("Version"));
    for (label, value) in [(t("Version"), version), (t("Platform"), platform.name()), (t("Renderer"), renderer)] {
        if r.visible(&[label, value]) {
            r.add(
                div()
                    .flex()
                    .items_center()
                    .h(px(m::MENU_ITEM_HEIGHT))
                    .child(label_column(label, m::SETTINGS_LABEL_WIDTH / 2.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(value.to_owned())),
            );
        }
    }
    r.section(t("Settings folder"));
    let folder = config_dir.to_string_lossy().into_owned();
    let label = t("Open settings folder");
    if r.visible(&[label, &folder]) {
        r.add(div().text_color(p.text_secondary).child(folder));
        r.add(div().flex().child(button("open-config", label, p).on_click(move |_, _, _| {
            let dir = config_dir.clone();
            // Opening may start another program: keep it off the UI thread.
            crate::dialogs::spawn_worker("open-config", move || {
                if let Err(e) = platform.open(&dir, ParentWindow(0)) {
                    crate::notice::error(filemar_core::tf!("Cannot open “{}”: {}", dir.display(), e));
                }
            });
        })));
    }
}
