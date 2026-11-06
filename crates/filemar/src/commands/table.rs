//! The command table: label, shortcut, menu position. Order within a menu is the menu order; `group` changes
//! produce separators. Shortcuts follow Explorer and the browsers (`filemar-ui` §6).

use super::{Cmd, Command, Menu, NO_FOLDER_COLOR, alt, ctrl, ctrl_shift, key, shift};
use egui::{Key, KeyboardShortcut};
use filemar_core::settings::{Theme, ViewMode};

const fn c(
    id: Cmd,
    menu: Menu,
    group: u8,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
    ready: bool,
) -> Command {
    Command { id, label, shortcut, menu, group, submenu: None, ready }
}

const fn sub(id: Cmd, menu: Menu, group: u8, submenu: &'static str, label: &'static str, ready: bool) -> Command {
    Command { id, label, shortcut: None, menu, group, submenu: Some(submenu), ready }
}

use Menu::*;

#[rustfmt::skip]
pub static COMMANDS: &[Command] = &[
    // ---- File
    c(Cmd::NewWindow, File, 0, "New window", ctrl(Key::N), false),
    c(Cmd::NewTab, File, 0, "New tab", ctrl(Key::T), false),
    c(Cmd::ReopenClosedWindow, File, 0, "Reopen closed window", None, false),
    c(Cmd::NewFolder, File, 0, "New folder", ctrl_shift(Key::N), false),
    c(Cmd::NewTextDocument, File, 0, "New text document", None, false),
    c(Cmd::Open, File, 1, "Open", key(Key::Enter), true),
    c(Cmd::OpenInNewTab, File, 1, "Open in new tab", ctrl(Key::Enter), false),
    c(Cmd::OpenWith, File, 1, "Open with …", None, false),
    c(Cmd::RunAsAdmin, File, 1, "Run as administrator", None, false),
    c(Cmd::QuickLook, File, 1, "Quick look", key(Key::Space), false),
    c(Cmd::ExtractHere, File, 2, "Extract here", None, false),
    c(Cmd::ExtractTo, File, 2, "Extract to …", None, false),
    c(Cmd::CompressToZip, File, 2, "Compress to ZIP", None, false),
    c(Cmd::OpenInSystemFileManager, File, 3, "Open in system file manager", None, false),
    c(Cmd::Properties, File, 3, "Properties", alt(Key::Enter), false),
    c(Cmd::CloseWindow, File, 4, "Close window", alt(Key::F4), true),
    c(Cmd::Exit, File, 4, "Exit", ctrl(Key::Q), true),
    // ---- Edit
    c(Cmd::Undo, Edit, 0, "Undo", ctrl(Key::Z), false),
    c(Cmd::Cut, Edit, 1, "Cut", ctrl(Key::X), false),
    c(Cmd::Copy, Edit, 1, "Copy", ctrl(Key::C), false),
    c(Cmd::Paste, Edit, 1, "Paste", ctrl(Key::V), false),
    c(Cmd::CopyToSecondList, Edit, 1, "Copy to second list", None, false),
    c(Cmd::MoveToSecondList, Edit, 1, "Move to second list", None, false),
    c(Cmd::Rename, Edit, 2, "Rename", key(Key::F2), true),
    c(Cmd::RenameMultiple, Edit, 2, "Rename multiple …", None, false),
    c(Cmd::Delete, Edit, 2, "Delete", key(Key::Delete), false),
    c(Cmd::DeletePermanently, Edit, 2, "Delete permanently", shift(Key::Delete), false),
    c(Cmd::ShowFileOperations, Edit, 3, "Show file operations …", None, false),
    c(Cmd::SelectAll, Edit, 4, "Select all", ctrl(Key::A), true),
    c(Cmd::InvertSelection, Edit, 4, "Invert selection", None, true),
    c(Cmd::CopyPath, Edit, 4, "Copy path", ctrl_shift(Key::C), true),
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
    c(Cmd::HiddenItems, View, 1, "Hidden items", ctrl(Key::H), true),
    c(Cmd::ShowThumbnails, View, 1, "Show thumbnails", None, true),
    c(Cmd::SecondList, View, 2, "Second list", ctrl_shift(Key::D), false),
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
    c(Cmd::CalculateFolderSizes, View, 4, "Calculate folder sizes", None, false),
    c(Cmd::Refresh, View, 4, "Refresh", key(Key::F5), true),
    // ---- Go
    c(Cmd::Back, Go, 0, "Back", alt(Key::ArrowLeft), false),
    c(Cmd::Forward, Go, 0, "Forward", alt(Key::ArrowRight), false),
    c(Cmd::ParentFolder, Go, 0, "Parent folder", alt(Key::ArrowUp), true),
    c(Cmd::EnterAddress, Go, 1, "Enter address", ctrl(Key::L), false),
    c(Cmd::QuickJump, Go, 1, "Quick jump …", ctrl(Key::P), false),
    c(Cmd::CommandPalette, Go, 1, "Commands …", ctrl_shift(Key::P), true),
    c(Cmd::Filter, Go, 2, "Filter / search", ctrl(Key::F), false),
    c(Cmd::SearchSubfolders, Go, 2, "Search subfolders", ctrl_shift(Key::F), false),
    c(Cmd::SearchContents, Go, 2, "Search file contents", ctrl_shift(Key::I), false),
    // ---- Tabs
    c(Cmd::CloseTab, Tabs, 0, "Close tab", ctrl(Key::W), false),
    c(Cmd::ReopenClosedTab, Tabs, 0, "Reopen closed tab", ctrl_shift(Key::T), false),
    c(Cmd::DuplicateTab, Tabs, 0, "Duplicate tab", None, false),
    c(Cmd::NextTab, Tabs, 1, "Next tab", ctrl(Key::Tab), false),
    c(Cmd::PreviousTab, Tabs, 1, "Previous tab", ctrl_shift(Key::Tab), false),
    // ---- Favorites, Tools, Help
    c(Cmd::ToggleFavorite, Favorites, 0, "Add to favorites", ctrl(Key::D), false),
    c(Cmd::Settings, Tools, 0, "Settings …", None, false),
    c(Cmd::KeyboardShortcuts, Help, 0, "Keyboard shortcuts", key(Key::F1), false),
    c(Cmd::CheckForUpdates, Help, 0, "Check for updates", None, false),
    c(Cmd::About, Help, 0, "About filemar", None, false),
];
