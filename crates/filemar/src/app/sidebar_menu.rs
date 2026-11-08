//! The context menu of a navigation pane section header: move the section, hide it, show hidden sections (a row's
//! menu is `side_row_menu.rs`).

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
