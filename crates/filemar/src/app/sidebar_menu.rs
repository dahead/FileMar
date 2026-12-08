//! The context menu of a navigation pane section header: move the section, hide it, show hidden sections, and for
//! Favorites "Manage …" (its settings page); a row's menu is in the `side_row_menu` module.

use super::Root;
use super::dialog;
use super::nav_pane;
use crate::app_state::settings_store::SettingsStore;
use crate::sidebar::{Section, SideAction, Sidebar};
use crate::widgets::menu::MenuEntry;
use filemar_core::navigation::Visibility;
use filemar_core::step::Step;
use filemar_i18n::t;
use gpui::Context;

/// The menu of a section header.
pub(super) fn section_menu(sidebar: &Sidebar, section: Section, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let weak = cx.weak_entity();
    let run = |action: SideAction| {
        let weak = weak.clone();
        move |window: &mut gpui::Window, cx: &mut gpui::App| {
            let _ = weak
                .update(cx, |root, cx| root.with_part(nav_pane::at, window, cx, |p, wcx| p.act(action.clone(), wcx)));
        }
    };
    let layout = &SettingsStore::read(cx).navigation.sidebar_sections;
    let title = t(section.title());
    let shown = |s| sidebar.has_section(s);
    let mut entries = vec![
        MenuEntry::item(t("common.move_up"), run(SideAction::MoveSection(section, Step::Previous)))
            .enabled(layout.can_move_among(section, Step::Previous, &shown)),
        MenuEntry::item(t("common.move_down"), run(SideAction::MoveSection(section, Step::Next)))
            .enabled(layout.can_move_among(section, Step::Next, &shown)),
        MenuEntry::Separator,
        MenuEntry::item(
            filemar_i18n::tf!("sidebar.hide", title),
            run(SideAction::ShowSection(section, Visibility::Hidden)),
        ),
    ];
    entries.push(MenuEntry::Separator);
    entries.push(sections_submenu(cx));
    if section == Section::Cloud {
        entries.push(MenuEntry::Separator);
        let new_pair = crate::commands::Command::get(crate::commands::Cmd::NewSyncPair).text();
        entries.push(MenuEntry::item(new_pair, run(SideAction::NewPair)).enabled(super::sync::rsync_found(cx)));
        entries.push(MenuEntry::item(t("cloud.refresh"), run(SideAction::RefreshCloud)));
        let weak = weak.clone();
        let text = crate::commands::Command::get(crate::commands::Cmd::CloudSettings).text();
        entries.push(MenuEntry::item(text, move |window, cx| {
            let _ = weak.update(cx, |root, cx| {
                root.with_part(dialog::at, window, cx, |d, wcx| d.open_settings(crate::prefs::Page::Cloud, wcx))
            });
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
    if crate::prefs::SettingsSection::managing(section).is_some() {
        entries.push(MenuEntry::Separator);
        entries.push(MenuEntry::item(t("sidebar.manage"), run(SideAction::Manage(section))));
    }
    entries
}

/// Sections ▸: every section with a check mark – the way back for hidden ones.
fn sections_submenu(cx: &mut Context<Root>) -> MenuEntry {
    let weak = cx.weak_entity();
    let settings = SettingsStore::read(cx);
    let layout = &settings.navigation.sidebar_sections;
    let sections: Vec<MenuEntry> = layout
        .ordered()
        .into_iter()
        .map(|s| {
            let visibility = layout.visibility(s);
            let weak = weak.clone();
            MenuEntry::item(t(s.title()), move |window, cx| {
                let _ = weak.update(cx, |root, cx| {
                    root.with_part(nav_pane::at, window, cx, |p, wcx| {
                        p.act(SideAction::ShowSection(s, visibility.toggled()), wcx)
                    })
                });
            })
            .checked(visibility == Visibility::Shown)
        })
        .collect();
    MenuEntry::submenu(t("sidebar.sections"), sections)
}
