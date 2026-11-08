//! The command table: label, shortcut, menu position. Order within a menu is the menu order; `group` changes
//! produce separators. Shortcuts follow Explorer and the browsers (`filemar-ui` §6).

use super::key::{Key, KeyboardShortcut, Modifiers};
use super::{Cmd, Command, Menu, NO_FOLDER_COLOR, alt, ctrl, ctrl_shift, key, shift};
use filemar_core::copy_path::PathFormat;
use filemar_core::listing::group::GroupBy;
use filemar_core::listing::sort::SortKey;
use filemar_core::settings::{Theme, ViewMode};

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
    c(Cmd::NewWindow, File, 0, "New window", ctrl(Key::N), true),
    c(Cmd::NewTab, File, 0, "New tab", ctrl(Key::T), true),
    c(Cmd::ReopenClosedWindow, File, 0, "Reopen closed window", None, true),
    c(Cmd::NewFolder, File, 0, "New folder", ctrl_shift(Key::N), true),
    c(Cmd::NewTextDocument, File, 0, "New text document", None, true),
    c(Cmd::CreateShortcut, File, 0, "Create shortcut", None, true),
    c(Cmd::Open, File, 1, "Open", key(Key::Enter), true),
    c(Cmd::OpenInNewTab, File, 1, "Open in new tab", ctrl(Key::Enter), true),
    c(Cmd::OpenInNewWindow, File, 1, "Open in new window", None, true),
    c(Cmd::OpenFileLocation, File, 1, "Open file location", None, true),
    c(Cmd::OpenLinkTarget, File, 1, "Open link target", None, true),
    c(Cmd::OpenWith, File, 1, "Open with …", None, true),
    c(Cmd::RunAsAdmin, File, 1, "Run as administrator", None, true),
    c(Cmd::QuickLook, File, 1, "Quick look", key(Key::Space), true),
    c(Cmd::ExtractHere, File, 2, "Extract here", None, true),
    c(Cmd::ExtractTo, File, 2, "Extract to …", None, true),
    c(Cmd::CompressToZip, File, 2, "Compress to ZIP", None, true),
    c(Cmd::OpenInSystemFileManager, File, 3, "Open in system file manager", None, true),
    c(Cmd::OpenInTerminal, File, 3, "Open in terminal", None, true),
    c(Cmd::ShowMoreOptions, File, 3, "Show more options …", None, true),
    c(Cmd::Properties, File, 3, "Properties", alt(Key::Enter), true),
    c(Cmd::CloseWindow, File, 4, "Close window", alt(Key::F4), true),
    c(Cmd::Exit, File, 4, "Exit", ctrl(Key::Q), true),
    // ---- Edit
    c(Cmd::Undo, Edit, 0, "Undo", ctrl(Key::Z), true),
    c(Cmd::Cut, Edit, 1, "Cut", ctrl(Key::X), true),
    c(Cmd::Copy, Edit, 1, "Copy", ctrl(Key::C), true),
    c(Cmd::Paste, Edit, 1, "Paste", ctrl(Key::V), true),
    c(Cmd::PasteIntoFolder, Edit, 1, "Paste into folder", None, true),
    sub_key(Cmd::PasteAsLink, Edit, 1, "Paste special", "Paste as link", None),
    sub_key(Cmd::PasteAsHardLink, Edit, 1, "Paste special", "Paste as hard link", None),
    c(Cmd::CopyToSecondList, Edit, 1, "Copy to second list", None, true),
    c(Cmd::MoveToSecondList, Edit, 1, "Move to second list", None, true),
    c(Cmd::Rename, Edit, 2, "Rename", key(Key::F2), true),
    c(Cmd::RenameMultiple, Edit, 2, "Rename multiple …", None, true),
    c(Cmd::Delete, Edit, 2, "Delete", key(Key::Delete), true),
    c(Cmd::DeletePermanently, Edit, 2, "Delete permanently", shift(Key::Delete), true),
    c(Cmd::RestoreFromTrash, Edit, 2, "Restore", None, true),
    c(Cmd::EmptyTrash, Edit, 2, "Empty trash", None, true),
    c(Cmd::ShowFileOperations, Edit, 3, "Show file operations …", None, true),
    c(Cmd::SelectAll, Edit, 4, "Select all", ctrl(Key::A), true),
    c(Cmd::InvertSelection, Edit, 4, "Invert selection", None, true),
    c(Cmd::SelectByPattern, Edit, 4, "Select by pattern …", None, true),
    c(Cmd::DeselectByPattern, Edit, 4, "Deselect by pattern …", None, true),
    c(Cmd::SelectDifferences, Edit, 4, "Select differences", None, true),
    c(Cmd::CopyPath, Edit, 4, "Copy path", ctrl_shift(Key::C), true),
    sub(Cmd::CopyPathAs(PathFormat::Name), Edit, 4, "Copy path as", "Name", true),
    sub(Cmd::CopyPathAs(PathFormat::Folder), Edit, 4, "Copy path as", "Folder path", true),
    sub(Cmd::CopyPathAs(PathFormat::Quoted), Edit, 4, "Copy path as", "Quoted path", true),
    sub(Cmd::CopyPathAs(PathFormat::Uri), Edit, 4, "Copy path as", "File URI", true),
    sub(Cmd::CopyPathAs(PathFormat::ForwardSlashes), Edit, 4, "Copy path as", "Path with forward slashes", true),
    c(Cmd::CopyHash, Edit, 4, "Copy hash", None, true),
    sub(Cmd::FolderColor(0), Edit, 5, "Folder color", "Red", true),
    sub(Cmd::FolderColor(1), Edit, 5, "Folder color", "Orange", true),
    sub(Cmd::FolderColor(2), Edit, 5, "Folder color", "Yellow", true),
    sub(Cmd::FolderColor(3), Edit, 5, "Folder color", "Green", true),
    sub(Cmd::FolderColor(4), Edit, 5, "Folder color", "Teal", true),
    sub(Cmd::FolderColor(5), Edit, 5, "Folder color", "Blue", true),
    sub(Cmd::FolderColor(6), Edit, 5, "Folder color", "Purple", true),
    sub(Cmd::FolderColor(7), Edit, 5, "Folder color", "Pink", true),
    sub(Cmd::FolderColor(8), Edit, 5, "Folder color", "Gray", true),
    sub(Cmd::FolderColor(NO_FOLDER_COLOR), Edit, 5, "Folder color", "No color", true),
    // ---- View
    c(Cmd::View(ViewMode::Details), View, 0, "Details", None, true),
    c(Cmd::View(ViewMode::List), View, 0, "List", None, true),
    c(Cmd::View(ViewMode::Tiles), View, 0, "Tiles", None, true),
    c(Cmd::View(ViewMode::MediumIcons), View, 0, "Medium icons", None, true),
    c(Cmd::View(ViewMode::LargeIcons), View, 0, "Large icons", None, true),
    c(Cmd::Zoom(true), View, 0, "Zoom in", ctrl(Key::Plus), true),
    c(Cmd::Zoom(false), View, 0, "Zoom out", ctrl(Key::Minus), true),
    c(Cmd::HiddenItems, View, 1, "Hidden items", ctrl(Key::H), true),
    c(Cmd::ShowThumbnails, View, 1, "Show thumbnails", None, true),
    c(Cmd::Sidebar, View, 2, "Navigation pane", None, true),
    c(Cmd::StatusBar, View, 2, "Status bar", None, true),
    c(Cmd::PreviewPane, View, 2, "Preview pane", alt(Key::P), true),
    c(Cmd::SecondList, View, 2, "Second list", ctrl_shift(Key::D), true),
    c(Cmd::CompareLists, View, 2, "Compare the two lists", None, true),
    c(Cmd::AlwaysShowMenuBar, View, 2, "Always show menu bar", None, true),
    sub(Cmd::Theme(Theme::System), View, 2, "Theme", "Use system setting", true),
    sub(Cmd::Theme(Theme::Light), View, 2, "Theme", "Light", true),
    sub(Cmd::Theme(Theme::Dark), View, 2, "Theme", "Dark", true),
    sub(Cmd::Theme(Theme::Graphite), View, 2, "Theme", "Graphite (dark)", true),
    sub(Cmd::Theme(Theme::Midnight), View, 2, "Theme", "Midnight (dark)", true),
    sub(Cmd::Theme(Theme::Slate), View, 2, "Theme", "Slate (dark)", true),
    sub(Cmd::Theme(Theme::Sand), View, 2, "Theme", "Sand (light)", true),
    sub(Cmd::Theme(Theme::Sage), View, 2, "Theme", "Sage (light)", true),
    sub(Cmd::Theme(Theme::Cyberpunk), View, 2, "Theme", "Cyberpunk (dark)", true),
    sub(Cmd::Theme(Theme::Neon), View, 2, "Theme", "Neon (dark)", true),
    sub(Cmd::Theme(Theme::Miami), View, 2, "Theme", "Miami (dark)", true),
    c(Cmd::FullScreen, View, 3, "Full screen", key(Key::F11), true),
    c(Cmd::FullScreenCycle, View, 3, "Full screen with the current tab only", shift(Key::F11), true),
    sub(Cmd::SortBy(SortKey::Name), View, 4, "Sort by", "Name", true),
    sub(Cmd::SortBy(SortKey::Modified), View, 4, "Sort by", "Date modified", true),
    sub(Cmd::SortBy(SortKey::Type), View, 4, "Sort by", "Type", true),
    sub(Cmd::SortBy(SortKey::Size), View, 4, "Sort by", "Size", true),
    sub(Cmd::SortBy(SortKey::Created), View, 4, "Sort by", "Date created", true),
    sub(Cmd::SortDescending(false), View, 4, "Sort by", "Ascending", true),
    sub(Cmd::SortDescending(true), View, 4, "Sort by", "Descending", true),
    sub(Cmd::GroupBy(GroupBy::None), View, 4, "Group by", "(None)", true),
    sub(Cmd::GroupBy(GroupBy::Type), View, 4, "Group by", "Type", true),
    sub(Cmd::GroupBy(GroupBy::Modified), View, 4, "Group by", "Date modified", true),
    sub(Cmd::GroupBy(GroupBy::Size), View, 4, "Group by", "Size", true),
    c(Cmd::CalculateFolderSizes, View, 4, "Calculate folder sizes", None, true),
    c(Cmd::Refresh, View, 4, "Refresh", key(Key::F5), true),
    // ---- Go
    c(Cmd::Back, Go, 0, "Back", alt(Key::ArrowLeft), true),
    c(Cmd::Forward, Go, 0, "Forward", alt(Key::ArrowRight), true),
    c(Cmd::ParentFolder, Go, 0, "Parent folder", alt(Key::ArrowUp), true),
    c(Cmd::EnterAddress, Go, 1, "Enter address", ctrl(Key::L), true),
    c(Cmd::RecentFolders, Go, 1, "Recent folders", alt(Key::ArrowDown), true),
    c(Cmd::RecentFiles, Go, 1, "Recent files …", ctrl_shift(Key::O), true),
    c(Cmd::OpenTrash, Go, 1, "Trash", None, true),
    c(Cmd::QuickJump, Go, 1, "Quick jump …", ctrl(Key::P), true),
    c(Cmd::CommandPalette, Go, 1, "Commands …", ctrl_shift(Key::P), true),
    c(Cmd::FocusNextPane, Go, 1, "Next pane", key(Key::F6), true),
    c(Cmd::FocusPreviousPane, Go, 1, "Previous pane", shift(Key::F6), true),
    c(Cmd::Filter, Go, 2, "Filter", ctrl(Key::F), true),
    c(Cmd::SearchSubfolders, Go, 2, "Search subfolders", ctrl_shift(Key::F), true),
    c(Cmd::SearchContents, Go, 2, "Search file contents", ctrl_shift(Key::I), true),
    // ---- Tabs
    c(Cmd::CloseTab, Tabs, 0, "Close tab", ctrl(Key::W), true),
    c(Cmd::ReopenClosedTab, Tabs, 0, "Reopen closed tab", ctrl_shift(Key::T), true),
    c(Cmd::DuplicateTab, Tabs, 0, "Duplicate tab", None, true),
    c(Cmd::PinTab, Tabs, 0, "Pin tab", None, true),
    c(Cmd::MoveTabToNewWindow, Tabs, 0, "Move tab to new window", None, true),
    c(Cmd::CloseOtherTabs, Tabs, 1, "Close other tabs", None, true),
    c(Cmd::CloseTabsToRight, Tabs, 1, "Close tabs to the right", None, true),
    c(Cmd::AddTabToNewGroup, Tabs, 2, "Add tab to new group", None, true),
    c(Cmd::RemoveTabFromGroup, Tabs, 2, "Remove tab from group", None, true),
    c(Cmd::TabSessions, Tabs, 2, "Tab sessions …", None, true),
    c(Cmd::ListAllTabs, Tabs, 3, "List all tabs", ctrl_shift(Key::A), true),
    c(Cmd::NextTab, Tabs, 3, "Next tab", ctrl(Key::Tab), true),
    c(Cmd::PreviousTab, Tabs, 3, "Previous tab", ctrl_shift(Key::Tab), true),
    sub_key(Cmd::SwitchTab(1), Tabs, 3, "Go to tab", "Tab 1", ctrl(Key::Num1)),
    sub_key(Cmd::SwitchTab(2), Tabs, 3, "Go to tab", "Tab 2", ctrl(Key::Num2)),
    sub_key(Cmd::SwitchTab(3), Tabs, 3, "Go to tab", "Tab 3", ctrl(Key::Num3)),
    sub_key(Cmd::SwitchTab(4), Tabs, 3, "Go to tab", "Tab 4", ctrl(Key::Num4)),
    sub_key(Cmd::SwitchTab(5), Tabs, 3, "Go to tab", "Tab 5", ctrl(Key::Num5)),
    sub_key(Cmd::SwitchTab(6), Tabs, 3, "Go to tab", "Tab 6", ctrl(Key::Num6)),
    sub_key(Cmd::SwitchTab(7), Tabs, 3, "Go to tab", "Tab 7", ctrl(Key::Num7)),
    sub_key(Cmd::SwitchTab(8), Tabs, 3, "Go to tab", "Tab 8", ctrl(Key::Num8)),
    sub_key(Cmd::SwitchTab(9), Tabs, 3, "Go to tab", "Last tab", ctrl(Key::Num9)),
    // ---- Shell (Ctrl+` also matches the key left of 1 on layouts without a backtick key, see `app::terminal`)
    c(Cmd::ToggleShell, Shell, 0, "Show shell", ctrl(Key::Backtick), true),
    c(Cmd::NewShell, Shell, 0, "New shell", None, true),
    c(Cmd::NewShellTab, Shell, 0, "New shell tab", ctrl_shift(Key::Backtick), true),
    c(Cmd::ShellsBelow, Shell, 2, "Shells below the list", None, true),
    c(Cmd::ShellFollowsFolder, Shell, 2, "Shell follows folder", None, true),
    c(Cmd::RestartShell, Shell, 3, "Restart shell", None, true),
    c(Cmd::ClearScrollback, Shell, 3, "Clear scrollback", None, true),
    c(Cmd::MoveShellToTab, Shell, 3, "Move shell to new tab", None, true),
    c(Cmd::MoveShellToFolderTab, Shell, 3, "Move shell to folder tab", None, true),
    c(Cmd::ShellAsOtherUser, Shell, 4, "Open shell as other user …", None, true),
    c(Cmd::RestartAsAdmin, Shell, 4, "Restart filemar as administrator", None, true),
    c(Cmd::CloseShell, Shell, 3, "Close shell", None, true),
    // ---- Favorites, Tools, Help
    c(Cmd::ToggleFavorite, Favorites, 0, "Favorite", ctrl(Key::D), true),
    c(Cmd::AddToFavorites, Favorites, 1, "Add to favorites", None, true),
    c(Cmd::RemoveFromFavorites, Favorites, 1, "Remove from favorites", None, true),
    c(Cmd::Settings, Tools, 0, "Settings …", ctrl(Key::Comma), true),
    c(Cmd::DiskUsage, Tools, 0, "Disk usage …", None, true),
    c(Cmd::EditCustomCommands, Tools, 1, "Custom commands …", None, true),
    c(Cmd::ConnectToServer, Tools, 2, "Connect to server …", None, true),
    c(Cmd::MapNetworkDrive, Tools, 2, "Map network drive …", None, true),
    c(Cmd::DisconnectNetworkDrive, Tools, 2, "Disconnect network drive …", None, true),
    c(Cmd::KeyboardShortcuts, Help, 0, "Keyboard shortcuts", key(Key::F1), true),
    c(Cmd::CheckForUpdates, Help, 0, "Check for updates", None, true),
    c(Cmd::About, Help, 0, "About filemar", None, true),
];

const fn k(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// Second shortcuts known from Explorer and the browsers. Not editable; they stay active while the command keeps
/// its default shortcut (see `shortcuts_by_specificity`).
#[rustfmt::skip]
pub static ALIASES: &[(Cmd, KeyboardShortcut)] = &[
    (Cmd::CloseTab, k(Modifiers::COMMAND, Key::F4)),
    (Cmd::Filter, k(Modifiers::COMMAND, Key::E)),
    (Cmd::Filter, k(Modifiers::NONE, Key::F3)),
    (Cmd::QuickJump, k(Modifiers::COMMAND, Key::K)),
    (Cmd::EnterAddress, k(Modifiers::ALT, Key::D)),
    (Cmd::EnterAddress, k(Modifiers::NONE, Key::F4)),
    (Cmd::Refresh, k(Modifiers::COMMAND, Key::R)),
    (Cmd::NextTab, k(Modifiers::COMMAND, Key::PageDown)),
    (Cmd::PreviousTab, k(Modifiers::COMMAND, Key::PageUp)),
];
