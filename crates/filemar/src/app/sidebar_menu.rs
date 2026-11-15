//! The context menu of a navigation pane section header: move the section, hide it, show hidden sections, and for
//! Pinned, Favorites and Bookmarks "Manage …" (their settings page); a row's menu is `side_row_menu.rs`.

use super::Root;
use crate::shared::Shared;
use crate::sidebar::{Section, SideAction};
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use gpui::Context;

impl Root {
    /// The menu of a section header.
    pub(super) fn section_menu(&self, section: Section, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let weak = cx.weak_entity();
        let run = |action: SideAction| {
            let weak = weak.clone();
            move |window: &mut gpui::Window, cx: &mut gpui::App| {
                let _ = weak.update(cx, |root, cx| root.side_action(action.clone(), window, cx));
            }
        };
        let layout = &Shared::get(cx).settings.sidebar_sections;
        let title = t(section.title());
        let shown = |s| self.chrome.sidebar.has_section(s);
        let mut entries = vec![
            MenuEntry::item(t("Move up"), run(SideAction::MoveSection(section, -1)))
                .enabled(layout.can_move_among(section, -1, &shown)),
            MenuEntry::item(t("Move down"), run(SideAction::MoveSection(section, 1)))
                .enabled(layout.can_move_among(section, 1, &shown)),
            MenuEntry::Separator,
            MenuEntry::item(filemar_core::tf!("Hide “{}”", title), run(SideAction::HideSection(section, true))),
        ];
        entries.push(MenuEntry::Separator);
        entries.push(self.sections_submenu(cx));
        // Pinned, Favorites and Bookmarks are lists the user keeps: their settings page manages them.
        if crate::prefs::Page::managing(section).is_some() {
            entries.push(MenuEntry::Separator);
            entries.push(MenuEntry::item(t("Manage …"), run(SideAction::Manage(section))));
        }
        entries
    }

    /// Sections ▸: every section with a check mark – the way back for hidden ones.
    fn sections_submenu(&self, cx: &mut Context<Self>) -> MenuEntry {
        let weak = cx.weak_entity();
        let shared = Shared::get(cx);
        let layout = &shared.settings.sidebar_sections;
        let sections: Vec<MenuEntry> = layout
            .ordered()
            .into_iter()
            .filter(|&s| s != Section::Bookmarks || shared.platform.capabilities().bookmarks)
            .map(|s| {
                let hidden = layout.is_hidden(s);
                let weak = weak.clone();
                MenuEntry::item(t(s.title()), move |window, cx| {
                    let _ =
                        weak.update(cx, |root, cx| root.side_action(SideAction::HideSection(s, !hidden), window, cx));
                })
                .checked(!hidden)
            })
            .collect();
        MenuEntry::Submenu { label: t("Sections").into(), entries: sections }
    }
}
