//! The navigation pane's context menus: a row's (open, pin / unpin, favorites, network drives, volumes) and a
//! section header's (move the section, hide it, show hidden sections).

use super::Root;
use crate::shared::Shared;
use crate::sidebar::{Row, Section, SideAction};
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use gpui::Context;

impl Root {
    pub(super) fn side_menu(&self, row: &Row, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let weak = cx.weak_entity();
        let item = |label: &'static str, action: SideAction| {
            let weak = weak.clone();
            MenuEntry::item(t(label), move |window, cx| {
                let _ = weak.update(cx, |root, cx| root.side_action(action.clone(), window, cx));
            })
        };
        let path = row.path.clone();
        if row.file {
            return vec![
                item("Open", SideAction::OpenFile(path.clone())),
                item("Open file location", SideAction::ShowInFolder(path.clone())),
                MenuEntry::Separator,
                item("Remove from favorites", SideAction::RemoveFavoriteFile(path)),
            ];
        }
        let volume = Root::volume_entries(&path, &cx.weak_entity(), cx);
        if filemar_core::virtual_folder::mount_device(&path).is_some() {
            return volume;
        }
        let shared = Shared::get(cx);
        let case = shared.platform.path_case();
        let system = shared.pins.active();
        let pinned = if system {
            shared.pins.contains(&path, case)
        } else {
            shared.settings.pinned_folders.iter().any(|x| case.eq(x, &path.to_string_lossy()))
        };
        let mut entries = vec![
            item("Open", SideAction::Go(path.clone())),
            item("Open in new tab", SideAction::GoNewTab(path.clone())),
            item("Open in new window", SideAction::NewWindow(path.clone())),
            MenuEntry::Separator,
            match row.section {
                Section::Favorites => item("Remove from favorites", SideAction::RemoveFavorite(path.clone())),
                _ if pinned && system => item("Unpin from Quick access", SideAction::Unpin(path.clone())),
                _ if pinned => item("Unpin from navigation pane", SideAction::Unpin(path.clone())),
                _ if system => item("Pin to Quick access", SideAction::Pin(path.clone())),
                _ => item("Pin to navigation pane", SideAction::Pin(path.clone())),
            },
        ];
        match &row.network {
            Some((false, Some(remote))) => {
                entries.push(MenuEntry::Separator);
                entries.push(item("Reconnect", SideAction::Reconnect(path, remote.clone())));
            }
            Some((true, _)) => {
                entries.push(MenuEntry::Separator);
                entries.push(item("Disconnect", SideAction::Disconnect(path)));
            }
            _ => {}
        }
        if !volume.is_empty() {
            entries.push(MenuEntry::Separator);
            entries.extend(volume);
        }
        entries
    }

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
        // Every section with a check mark: the way back for hidden ones.
        let sections = layout
            .ordered()
            .into_iter()
            .filter(|&s| s != Section::Bookmarks || !Shared::get(cx).platform.capabilities().system_pins)
            .map(|s| {
                let hidden = layout.is_hidden(s);
                MenuEntry::item(t(s.title()), run(SideAction::HideSection(s, !hidden))).checked(!hidden)
            })
            .collect();
        entries.push(MenuEntry::Separator);
        entries.push(MenuEntry::Submenu { label: t("Sections").into(), entries: sections });
        entries
    }
}
