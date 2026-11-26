//! The context menu of a navigation pane section header: move the section, hide it, show hidden sections, and for
//! Favorites "Manage …" (its settings page); a row's menu is `side_row_menu.rs`.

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
            MenuEntry::item(t("common.move_up"), run(SideAction::MoveSection(section, -1)))
                .enabled(layout.can_move_among(section, -1, &shown)),
            MenuEntry::item(t("common.move_down"), run(SideAction::MoveSection(section, 1)))
                .enabled(layout.can_move_among(section, 1, &shown)),
            MenuEntry::Separator,
            MenuEntry::item(filemar_core::tf!("sidebar.hide", title), run(SideAction::HideSection(section, true))),
        ];
        entries.push(MenuEntry::Separator);
        entries.push(self.sections_submenu(cx));
        if section == Section::Cloud {
            entries.push(MenuEntry::Separator);
            let new_pair = crate::commands::Command::get(crate::commands::Cmd::NewSyncPair).text();
            entries.push(MenuEntry::item(new_pair, run(SideAction::NewPair)).enabled(self.rsync_found(cx)));
            entries.push(MenuEntry::item(t("cloud.refresh"), run(SideAction::RefreshCloud)));
            let weak = weak.clone();
            let text = crate::commands::Command::get(crate::commands::Cmd::CloudSettings).text();
            entries.push(MenuEntry::item(text, move |window, cx| {
                let _ = weak.update(cx, |root, cx| root.open_settings(crate::prefs::Page::Cloud, window, cx));
            }));
        }
        if section == Section::SavedSearches {
            entries.push(MenuEntry::Separator);
            let weak = weak.clone();
            let text = crate::commands::Command::get(crate::commands::Cmd::NewSavedSearch).text();
            entries.push(MenuEntry::item(text, move |window, cx| {
                let _ = weak.update(cx, |root, cx| root.run_command(crate::commands::Cmd::NewSavedSearch, window, cx));
            }));
        }
        // The favorites are a list the user keeps: its settings page manages it.
        if crate::prefs::Page::managing(section).is_some() {
            entries.push(MenuEntry::Separator);
            entries.push(MenuEntry::item(t("sidebar.manage"), run(SideAction::Manage(section))));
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
        MenuEntry::submenu(t("sidebar.sections"), sections)
    }
}
