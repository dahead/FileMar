//! The command table: label, shortcut, menu position. Order within a menu is the menu order; `group` changes
//! produce separators. Shortcuts follow Explorer and the browsers (`filemar-ui` §6).

use super::key::{Key, KeyboardShortcut, Modifiers};
use super::{Cmd, Command, Menu, NO_FOLDER_COLOR, alt, ctrl, ctrl_shift, key, shift};
use filemar_core::compare::CompareMode;
use filemar_core::listing::group::GroupBy;
use filemar_core::listing::sort::SortKey;
use filemar_core::settings::{Theme, ViewMode};
use filemar_core::tr_mark;

const fn c(
    id: Cmd,
    menu: Menu,
    group: u8,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
    ready: bool,
) -> Command {
    Command { id, label, default_shortcut: shortcut, menu, group, submenu: None, ready }
}

const fn sub(id: Cmd, menu: Menu, group: u8, submenu: &'static str, label: &'static str, ready: bool) -> Command {
    Command { id, label, default_shortcut: None, menu, group, submenu: Some(submenu), ready }
}

const fn sub_key(
    id: Cmd,
    menu: Menu,
    group: u8,
    submenu: &'static str,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
) -> Command {
    Command { id, label, default_shortcut: shortcut, menu, group, submenu: Some(submenu), ready: true }
}

use Menu::*;

#[rustfmt::skip]
pub static COMMANDS: &[Command] = &[
    // ---- File
    c(Cmd::NewWindow, File, 0, tr_mark!("common.new_window"), ctrl(Key::N), true),
    c(Cmd::NewTab, File, 0, tr_mark!("common.new_tab"), ctrl(Key::T), true),
    c(Cmd::ReopenClosedWindow, File, 0, tr_mark!("cmd.reopen_closed_window"), None, true),
    c(Cmd::NewFolder, File, 0, tr_mark!("common.new_folder"), ctrl_shift(Key::N), true),
    c(Cmd::NewTextDocument, File, 0, tr_mark!("cmd.new_text_document"), None, true),
    c(Cmd::CreateShortcut, File, 0, tr_mark!("cmd.create_shortcut"), None, true),
    c(Cmd::Open, File, 1, tr_mark!("common.open"), key(Key::Enter), true),
    c(Cmd::OpenInNewTab, File, 1, tr_mark!("cmd.open_new_tab"), ctrl(Key::Enter), true),
    c(Cmd::OpenInNewTabGroup, File, 1, tr_mark!("cmd.open_new_tab_group"), None, true),
    c(Cmd::OpenInNewWindow, File, 1, tr_mark!("common.open_new_window"), None, true),
    c(Cmd::OpenFileLocation, File, 1, tr_mark!("common.open_file_location"), None, true),
    c(Cmd::OpenLinkTarget, File, 1, tr_mark!("cmd.open_link_target"), None, true),
    c(Cmd::OpenWith, File, 1, tr_mark!("cmd.open_with"), None, true),
    c(Cmd::RunAsAdmin, File, 1, tr_mark!("common.run_administrator"), None, true),
    c(Cmd::RestartAsAdmin, File, 1, tr_mark!("cmd.restart_filemar_administrator"), None, true),
    c(Cmd::QuickLook, File, 1, tr_mark!("cmd.quick_look"), key(Key::Space), true),
    c(Cmd::ExtractHere, File, 2, tr_mark!("cmd.extract_here"), None, true),
    c(Cmd::ExtractTo, File, 2, tr_mark!("cmd.extract_to"), None, true),
    c(Cmd::CompressToZip, File, 2, tr_mark!("cmd.compress_zip"), None, true),
    c(Cmd::OpenInSystemFileManager, File, 3, tr_mark!("cmd.open_system_file_manager"), None, true),
    c(Cmd::OpenInTerminal, File, 3, tr_mark!("cmd.open_terminal"), None, true),
    c(Cmd::ShowMoreOptions, File, 3, tr_mark!("cmd.show_more_options"), None, true),
    c(Cmd::Properties, File, 3, tr_mark!("cmd.properties"), alt(Key::Enter), true),
    c(Cmd::CloseWindow, File, 4, tr_mark!("cmd.close_window"), alt(Key::F4), true),
    c(Cmd::Exit, File, 4, tr_mark!("common.exit"), ctrl(Key::Q), true),
    // ---- Edit (undo, clipboard, organize, delete, select, marks, operations)
    c(Cmd::Undo, Edit, 0, tr_mark!("common.undo"), ctrl(Key::Z), true),
    c(Cmd::Redo, Edit, 0, tr_mark!("cmd.redo"), ctrl(Key::Y), true),
    c(Cmd::Cut, Edit, 1, tr_mark!("cmd.cut"), ctrl(Key::X), true),
    c(Cmd::Copy, Edit, 1, tr_mark!("common.copy"), ctrl(Key::C), true),
    c(Cmd::Paste, Edit, 1, tr_mark!("common.paste"), ctrl(Key::V), true),
    c(Cmd::PasteIntoFolder, Edit, 1, tr_mark!("cmd.paste_into_folder"), None, true),
    c(Cmd::CopyPath, Edit, 1, tr_mark!("cmd.copy_path"), ctrl_shift(Key::C), true),
    c(Cmd::CopyName, Edit, 1, tr_mark!("cmd.copy_name"), None, true),
    c(Cmd::Rename, Edit, 2, tr_mark!("common.rename"), key(Key::F2), true),
    c(Cmd::RenameMultiple, Edit, 2, tr_mark!("cmd.rename_multiple"), None, true),
    c(Cmd::CopyTo, Edit, 2, tr_mark!("cmd.copy_to"), None, true),
    c(Cmd::MoveTo, Edit, 2, tr_mark!("cmd.move_to"), None, true),
    c(Cmd::CopyToSecondList, Edit, 2, tr_mark!("cmd.copy_second_list"), key(Key::F7), true),
    c(Cmd::MoveToSecondList, Edit, 2, tr_mark!("cmd.move_second_list"), key(Key::F8), true),
    c(Cmd::Delete, Edit, 3, tr_mark!("common.delete"), key(Key::Delete), true),
    c(Cmd::DeletePermanently, Edit, 3, tr_mark!("common.delete_permanently"), shift(Key::Delete), true),
    c(Cmd::RestoreFromTrash, Edit, 3, tr_mark!("common.restore"), None, true),
    c(Cmd::EmptyTrash, Edit, 3, tr_mark!("common.empty_trash"), None, true),
    c(Cmd::SelectAll, Edit, 4, tr_mark!("cmd.select_all"), ctrl(Key::A), true),
    c(Cmd::SelectNone, Edit, 4, tr_mark!("cmd.select_none"), None, true),
    c(Cmd::InvertSelection, Edit, 4, tr_mark!("cmd.invert_selection"), None, true),
    c(Cmd::SelectByPattern, Edit, 4, tr_mark!("cmd.select_pattern"), None, true),
    c(Cmd::SelectDifferences, Edit, 4, tr_mark!("cmd.select_differences"), None, true),
    c(Cmd::GoToDifference(true), Edit, 4, tr_mark!("cmd.next_difference"), key(Key::F9), true),
    c(Cmd::GoToDifference(false), Edit, 4, tr_mark!("cmd.previous_difference"), shift(Key::F9), true),
    sub(Cmd::FolderColor(0), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.red"), true),
    sub(Cmd::FolderColor(1), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.orange"), true),
    sub(Cmd::FolderColor(2), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.yellow"), true),
    sub(Cmd::FolderColor(3), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.green"), true),
    sub(Cmd::FolderColor(4), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.teal"), true),
    sub(Cmd::FolderColor(5), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.blue"), true),
    sub(Cmd::FolderColor(6), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.purple"), true),
    sub(Cmd::FolderColor(7), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.pink"), true),
    sub(Cmd::FolderColor(8), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.gray"), true),
    sub(Cmd::FolderColor(NO_FOLDER_COLOR), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.no_color"), true),
    c(Cmd::ShowFileOperations, Edit, 6, tr_mark!("cmd.show_file_operations"), None, true),
    // ---- View: first exactly the command bar's View button (views, content, panes), then what only the menu has
    // (zoom, sort and group, menu bar, theme, full screen, refresh).
    c(Cmd::View(ViewMode::Details), View, 0, tr_mark!("cmd.details"), None, true),
    c(Cmd::View(ViewMode::List), View, 0, tr_mark!("cmd.list"), None, true),
    c(Cmd::View(ViewMode::Tiles), View, 0, tr_mark!("cmd.tiles"), None, true),
    c(Cmd::View(ViewMode::MediumIcons), View, 0, tr_mark!("cmd.medium_icons"), None, true),
    c(Cmd::View(ViewMode::LargeIcons), View, 0, tr_mark!("cmd.large_icons"), None, true),
    c(Cmd::View(ViewMode::Landscape), View, 0, tr_mark!("cmd.landscape"), None, true),
    c(Cmd::HiddenItems, View, 1, tr_mark!("cmd.hidden_items"), ctrl(Key::H), true),
    c(Cmd::ShowThumbnails, View, 1, tr_mark!("cmd.show_thumbnails"), None, true),
    c(Cmd::Sidebar, View, 2, tr_mark!("common.navigation_pane"), ctrl(Key::B), true),
    c(Cmd::CommandBar, View, 2, tr_mark!("common.command_bar"), ctrl_shift(Key::B), true),
    c(Cmd::StatusBar, View, 2, tr_mark!("cmd.status_bar"), None, true),
    c(Cmd::PreviewPane, View, 2, tr_mark!("common.preview_pane"), alt(Key::P), true),
    c(Cmd::SecondList, View, 2, tr_mark!("cmd.second_list"), ctrl_shift(Key::D), true),
    c(Cmd::CompareLists, View, 2, tr_mark!("cmd.compare_two_lists"), None, true),
    sub(Cmd::CompareMode(CompareMode::Fast), View, 2, tr_mark!("cmd.compare_by"), tr_mark!("cmd.compare_time_size"), true),
    sub(Cmd::CompareMode(CompareMode::Content), View, 2, tr_mark!("cmd.compare_by"), tr_mark!("cmd.compare_content"), true),
    sub(Cmd::CompareMode(CompareMode::Size), View, 2, tr_mark!("cmd.compare_by"), tr_mark!("cmd.compare_size"), true),
    sub(Cmd::CompareIgnoreHour, View, 2, tr_mark!("cmd.compare_by"), tr_mark!("cmd.compare_ignore_hour"), true),
    c(Cmd::Zoom(true), View, 3, tr_mark!("cmd.zoom_in"), ctrl(Key::Plus), true),
    c(Cmd::Zoom(false), View, 3, tr_mark!("cmd.zoom_out"), ctrl(Key::Minus), true),
    sub(Cmd::SortBy(SortKey::Name), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.name"), true),
    sub(Cmd::SortBy(SortKey::Modified), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_modified"), true),
    sub(Cmd::SortBy(SortKey::Type), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.type"), true),
    sub(Cmd::SortBy(SortKey::Size), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.size"), true),
    sub(Cmd::SortBy(SortKey::Created), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_created"), true),
    sub(Cmd::SortBy(SortKey::Accessed), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_accessed"), true),
    sub(Cmd::SortBy(SortKey::Changed), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_changed"), true),
    sub(Cmd::SortDescending(false), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.ascending"), true),
    sub(Cmd::SortDescending(true), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.descending"), true),
    sub(Cmd::GroupBy(GroupBy::None), View, 4, tr_mark!("common.group_by"), tr_mark!("cmd.none"), true),
    sub(Cmd::GroupBy(GroupBy::Type), View, 4, tr_mark!("common.group_by"), tr_mark!("common.type"), true),
    sub(Cmd::GroupBy(GroupBy::Modified), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_modified"), true),
    sub(Cmd::GroupBy(GroupBy::Created), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_created"), true),
    sub(Cmd::GroupBy(GroupBy::Accessed), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_accessed"), true),
    sub(Cmd::GroupBy(GroupBy::Changed), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_changed"), true),
    sub(Cmd::GroupBy(GroupBy::Size), View, 4, tr_mark!("common.group_by"), tr_mark!("common.size"), true),
    c(Cmd::CalculateFolderSizes, View, 4, tr_mark!("cmd.calculate_folder_sizes"), None, true),
    c(Cmd::SizeColumnsToFit, View, 4, tr_mark!("cmd.size_all_columns_to_fit"), None, true),
    c(Cmd::AlwaysShowMenuBar, View, 5, tr_mark!("cmd.always_show_menu_bar"), None, true),
    sub(Cmd::Theme(Theme::System), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.use_system_setting"), true),
    sub(Cmd::Theme(Theme::Light), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.light"), true),
    sub(Cmd::Theme(Theme::Dark), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.dark"), true),
    sub(Cmd::Theme(Theme::Graphite), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.graphite_dark"), true),
    sub(Cmd::Theme(Theme::Midnight), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.midnight_dark"), true),
    sub(Cmd::Theme(Theme::Slate), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.slate_dark"), true),
    sub(Cmd::Theme(Theme::Sand), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.sand_light"), true),
    sub(Cmd::Theme(Theme::Sage), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.sage_light"), true),
    sub(Cmd::Theme(Theme::Cyberpunk), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.cyberpunk_dark"), true),
    sub(Cmd::Theme(Theme::Neon), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.neon_dark"), true),
    sub(Cmd::Theme(Theme::Miami), View, 6, tr_mark!("common.theme"), tr_mark!("cmd.miami_dark"), true),
    c(Cmd::FullScreen, View, 7, tr_mark!("cmd.full_screen"), key(Key::F11), true),
    c(Cmd::FullScreenCycle, View, 7, tr_mark!("cmd.full_screen_current_tab"), shift(Key::F11), true),
    c(Cmd::Refresh, View, 8, tr_mark!("common.refresh"), key(Key::F5), true),
    // ---- Go
    c(Cmd::Back, Go, 0, tr_mark!("common.back"), alt(Key::ArrowLeft), true),
    c(Cmd::Forward, Go, 0, tr_mark!("common.forward"), alt(Key::ArrowRight), true),
    c(Cmd::ParentFolder, Go, 0, tr_mark!("cmd.parent_folder"), alt(Key::ArrowUp), true),
    c(Cmd::EnterAddress, Go, 1, tr_mark!("cmd.enter_address"), ctrl(Key::L), true),
    c(Cmd::RecentFolders, Go, 1, tr_mark!("common.recent_folders"), alt(Key::ArrowDown), true),
    c(Cmd::RecentFiles, Go, 1, tr_mark!("cmd.recent_files"), ctrl_shift(Key::O), true),
    c(Cmd::OpenTrash, Go, 1, tr_mark!("common.trash"), None, true),
    c(Cmd::QuickJump, Go, 1, tr_mark!("cmd.quick_jump"), ctrl(Key::P), true),
    c(Cmd::CommandPalette, Go, 1, tr_mark!("cmd.commands"), ctrl_shift(Key::P), true),
    c(Cmd::FocusNextPane, Go, 1, tr_mark!("cmd.next_pane"), key(Key::F6), true),
    c(Cmd::FocusPreviousPane, Go, 1, tr_mark!("cmd.previous_pane"), shift(Key::F6), true),
    c(Cmd::Filter, Go, 2, tr_mark!("cmd.filter"), ctrl(Key::F), true),
    c(Cmd::SearchSubfolders, Go, 2, tr_mark!("common.search_subfolders"), ctrl_shift(Key::F), true),
    c(Cmd::SearchContents, Go, 2, tr_mark!("common.search_file_contents"), ctrl_shift(Key::I), true),
    // ---- Tabs
    c(Cmd::CloseTab, Tabs, 0, tr_mark!("common.close_tab"), ctrl(Key::W), true),
    c(Cmd::ReopenClosedTab, Tabs, 0, tr_mark!("common.reopen_closed_tab"), ctrl_shift(Key::T), true),
    c(Cmd::DuplicateTab, Tabs, 0, tr_mark!("common.duplicate_tab"), None, true),
    c(Cmd::PinTab, Tabs, 0, tr_mark!("common.pin_tab"), None, true),
    c(Cmd::MoveTabToNewWindow, Tabs, 0, tr_mark!("common.move_tab_new_window"), None, true),
    c(Cmd::CloseOtherTabs, Tabs, 1, tr_mark!("common.close_other_tabs"), None, true),
    c(Cmd::CloseTabsToRight, Tabs, 1, tr_mark!("common.close_tabs_right"), None, true),
    c(Cmd::AddTabToNewGroup, Tabs, 2, tr_mark!("common.add_tab_new_group"), None, true),
    c(Cmd::RemoveTabFromGroup, Tabs, 2, tr_mark!("cmd.remove_tab_group"), None, true),
    c(Cmd::RenameTabGroup, Tabs, 2, tr_mark!("common.rename_group"), None, true),
    c(Cmd::TabSessions, Tabs, 2, tr_mark!("cmd.tab_sessions"), None, true),
    c(Cmd::ListAllTabs, Tabs, 3, tr_mark!("common.list_all_tabs"), ctrl_shift(Key::A), true),
    c(Cmd::NextTab, Tabs, 3, tr_mark!("cmd.next_tab"), ctrl(Key::Tab), true),
    c(Cmd::PreviousTab, Tabs, 3, tr_mark!("cmd.previous_tab"), ctrl_shift(Key::Tab), true),
    sub_key(Cmd::SwitchTab(1), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_1"), ctrl(Key::Num1)),
    sub_key(Cmd::SwitchTab(2), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_2"), ctrl(Key::Num2)),
    sub_key(Cmd::SwitchTab(3), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_3"), ctrl(Key::Num3)),
    sub_key(Cmd::SwitchTab(4), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_4"), ctrl(Key::Num4)),
    sub_key(Cmd::SwitchTab(5), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_5"), ctrl(Key::Num5)),
    sub_key(Cmd::SwitchTab(6), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_6"), ctrl(Key::Num6)),
    sub_key(Cmd::SwitchTab(7), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_7"), ctrl(Key::Num7)),
    sub_key(Cmd::SwitchTab(8), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_8"), ctrl(Key::Num8)),
    sub_key(Cmd::SwitchTab(9), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.last_tab"), ctrl(Key::Num9)),
    // ---- Shell (Ctrl+` also matches the key left of 1 on layouts without a backtick key, see `app::terminal`)
    c(Cmd::ToggleShell, Shell, 0, tr_mark!("cmd.show_shell"), ctrl(Key::Backtick), true),
    c(Cmd::NewShell, Shell, 0, tr_mark!("cmd.new_shell"), None, true),
    c(Cmd::NewShellTab, Shell, 0, tr_mark!("cmd.new_shell_tab"), ctrl_shift(Key::Backtick), true),
    c(Cmd::ShellsBelow, Shell, 2, tr_mark!("cmd.shells_below_list"), None, true),
    c(Cmd::ShellFollowsFolder, Shell, 2, tr_mark!("cmd.shell_follows_folder"), None, true),
    c(Cmd::RestartShell, Shell, 3, tr_mark!("common.restart_shell"), None, true),
    c(Cmd::ClearScrollback, Shell, 3, tr_mark!("common.clear_scrollback"), None, true),
    c(Cmd::MoveShellToTab, Shell, 3, tr_mark!("common.move_shell_new_tab"), None, true),
    c(Cmd::MoveShellToFolderTab, Shell, 3, tr_mark!("common.move_shell_folder_tab"), None, true),
    c(Cmd::CloseShell, Shell, 3, tr_mark!("common.close_shell"), None, true),
    c(Cmd::ShellAsOtherUser, Shell, 4, tr_mark!("cmd.open_shell_other_user"), None, true),
    // ---- Favorites, Tools, Help
    c(Cmd::ToggleFavorite, Favorites, 0, tr_mark!("common.favorite"), ctrl(Key::D), true),
    c(Cmd::AddToFavorites, Favorites, 1, tr_mark!("common.add_favorites"), None, true),
    c(Cmd::RemoveFromFavorites, Favorites, 1, tr_mark!("common.remove_favorites"), None, true),
    c(Cmd::Settings, Tools, 0, tr_mark!("cmd.settings"), ctrl(Key::Comma), true),
    c(Cmd::DiskUsage, Tools, 0, tr_mark!("cmd.disk_usage"), None, true),
    c(Cmd::EditCustomCommands, Tools, 1, tr_mark!("cmd.custom_commands"), None, true),
    c(Cmd::ConnectToServer, Tools, 2, tr_mark!("cmd.connect_server"), None, true),
    c(Cmd::MapNetworkDrive, Tools, 2, tr_mark!("cmd.map_network_drive"), None, true),
    c(Cmd::DisconnectNetworkDrive, Tools, 2, tr_mark!("cmd.disconnect_network_drive"), None, true),
    c(Cmd::KeyboardShortcuts, Help, 0, tr_mark!("common.keyboard_shortcuts"), key(Key::F1), true),
    c(Cmd::CheckForUpdates, Help, 0, tr_mark!("cmd.check_updates"), None, true),
    c(Cmd::About, Help, 0, tr_mark!("common.about_filemar"), None, true),
];

const fn k(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// Second shortcuts known from Explorer and the browsers. Not editable; they stay active while the command keeps
/// its default shortcut (see `shortcuts_by_specificity`).
#[rustfmt::skip]
pub static ALIASES: &[(Cmd, KeyboardShortcut)] = &[
    (Cmd::CloseTab, k(Modifiers::CTRL, Key::F4)),
    (Cmd::Filter, k(Modifiers::CTRL, Key::E)),
    (Cmd::Filter, k(Modifiers::NONE, Key::F3)),
    (Cmd::QuickJump, k(Modifiers::CTRL, Key::K)),
    (Cmd::EnterAddress, k(Modifiers::ALT, Key::D)),
    (Cmd::EnterAddress, k(Modifiers::NONE, Key::F4)),
    (Cmd::Refresh, k(Modifiers::CTRL, Key::R)),
    (Cmd::NextTab, k(Modifiers::CTRL, Key::PageDown)),
    (Cmd::PreviousTab, k(Modifiers::CTRL, Key::PageUp)),
    (Cmd::Redo, k(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::Z)),
];
