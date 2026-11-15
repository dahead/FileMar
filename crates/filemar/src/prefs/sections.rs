//! The navigation pane's sections on the files page: shown or hidden and their order. The lists inside Pinned,
//! Favorites and Bookmarks have pages of their own (`places/`).

use super::SettingsDialog;
use super::rows::{Rows, update_settings};
use crate::shared::Shared;
use crate::widgets::Tooltip;
use crate::widgets::controls::{help_text, small_button};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use filemar_core::sidebar::SidebarSection as Section;
use gpui::{Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};

/// The sections of the navigation pane: a check box each (shown) with up / down to reorder them.
pub fn sections(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("Navigation pane sections"));
    let help = t("Right-click a section header in the navigation pane for the same choices.");
    let bookmarks = Shared::get(cx).platform.capabilities().bookmarks;
    let layout = &s.sidebar_sections;
    // Bookmarks are the GTK bookmarks (Linux only).
    let sections: Vec<Section> =
        layout.ordered().into_iter().filter(|&x| x != Section::Bookmarks || bookmarks).collect();
    let titles: Vec<&str> = sections.iter().map(|x| t(x.title())).collect();
    let mut texts = titles.clone();
    texts.push(help);
    if !r.visible(&texts) {
        return;
    }
    let p = r.p;
    r.add(help_text(help, p));
    for (i, (&section, title)) in sections.iter().zip(titles).enumerate() {
        let shown = !layout.is_hidden(section);
        let (can_up, can_down) = (layout.can_move(section, -1), layout.can_move(section, 1));
        let up = small_button(("section-up", i), "↑", shown && can_up, p).tooltip(Tooltip::text(t("Move up")));
        let up = if shown && can_up {
            up.on_click(move |_, _, cx| update_settings(cx, |s| _ = s.sidebar_sections.move_section(section, -1)))
        } else {
            up
        };
        let down = small_button(("section-down", i), "↓", shown && can_down, p).tooltip(Tooltip::text(t("Move down")));
        let down = if shown && can_down {
            down.on_click(move |_, _, cx| update_settings(cx, |s| _ = s.sidebar_sections.move_section(section, 1)))
        } else {
            down
        };
        let check = crate::widgets::checkbox(("section", i), shown, title, p)
            .on_click(move |_, _, cx| update_settings(cx, |s| s.sidebar_sections.set_hidden(section, shown)));
        r.add(div().flex().items_center().gap(px(4.0)).child(up).child(down).child(div().pl(px(6.0)).child(check)));
    }
}
