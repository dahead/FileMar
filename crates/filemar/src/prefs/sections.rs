//! The navigation pane's sections on the Navigation pane page: shown or hidden (a switch each) and their order.

use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::Tooltip;
use crate::widgets::controls::{help_text, small_button, switch};
use filemar_core::navigation::SidebarSection as Section;
use filemar_core::navigation::Visibility;
use filemar_core::settings::Settings;
use filemar_core::step::Step;
use filemar_i18n::t;
use filemar_ui_base::theme::metrics as m;
use gpui::{ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};

/// The sections of the navigation pane: a check box each (shown) with up / down to reorder them.
pub(super) fn sections(r: &mut Rows, s: &Settings) {
    r.section(t("prefs.navigation_pane_sections"));
    let help = t("prefs.right_click_section_header");
    let layout = &s.navigation.sidebar_sections;
    let sections: Vec<Section> = layout.ordered();
    let titles: Vec<&str> = sections.iter().map(|x| t(x.title())).collect();
    let mut texts = titles.clone();
    texts.push(help);
    if !r.visible(&texts) {
        return;
    }
    let p = r.p();
    r.add(help_text(help, p));
    r.end_row();
    for (i, (&section, title)) in sections.iter().zip(titles).enumerate() {
        let visibility = layout.visibility(section);
        let shown = visibility == Visibility::Shown;
        let (can_up, can_down) = (layout.can_move(section, Step::Previous), layout.can_move(section, Step::Next));
        let up = small_button(("section-up", i), "↑", shown && can_up, p).tooltip(Tooltip::text(t("common.move_up")));
        let up = if shown && can_up {
            up.on_click(move |_, _, cx| {
                SettingsStore::update(cx, |s| _ = s.navigation.sidebar_sections.move_section(section, Step::Previous))
            })
        } else {
            up
        };
        let down =
            small_button(("section-down", i), "↓", shown && can_down, p).tooltip(Tooltip::text(t("common.move_down")));
        let down = if shown && can_down {
            down.on_click(move |_, _, cx| {
                SettingsStore::update(cx, |s| _ = s.navigation.sidebar_sections.move_section(section, Step::Next))
            })
        } else {
            down
        };
        let toggle = switch(("section", i), shown, true, p).on_click(move |_, _, cx| {
            SettingsStore::update(cx, |s| s.navigation.sidebar_sections.set_visibility(section, visibility.toggled()))
        });
        let controls = div()
            .flex()
            .items_center()
            .gap(px(m::SETTINGS_SPACE_S))
            .child(up)
            .child(down)
            .child(div().pl(px(m::SETTINGS_SPACE_L)).child(toggle));
        r.setting(title, "", controls);
    }
}
