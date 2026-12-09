//! Each command's id in the settings file ([`CommandId`]), under which the user's shortcut for it is stored: the
//! command's name, with its argument in parentheses where it has one. Written out per command, so renaming a variant
//! or an argument's type never changes what the settings file says; a view's command has the id its spec gives.

use super::cmd::Cmd;
use crate::tabs::Half;
use filemar_core::folder_colors::PaletteColor;
use filemar_core::settings::ColumnId;
use filemar_core::shortcuts::CommandId;
use filemar_core::step::Step;
use filemar_core::zoom::ZoomStep;
use filemar_fs::compare::{CompareMode, Keep};
use filemar_fs::listing::{FolderPlacement, GroupBy, SortDirection, SortKey};

impl Cmd {
    /// The command's id in the settings file (`NewTab`, `SwitchTab(3)`, `View(details)`, `FsnPrune`); `None` for a
    /// view's command that no registered view declares.
    pub(crate) fn command_id(self) -> Option<CommandId> {
        Some(match self {
            Cmd::SelectDuplicates(keep) => CommandId::with_argument("SelectDuplicates", keep_name(keep)),
            Cmd::GoToDifference(step) => CommandId::with_argument("GoToDifference", step == Step::Next),
            Cmd::CopyDifferences(to) => CommandId::with_argument("CopyDifferences", to == Half::Right),
            Cmd::FolderColor(color) => CommandId::with_argument("FolderColor", color_position(color)),
            Cmd::ToggleTag(slot) => CommandId::with_argument("ToggleTag", slot.number()),
            Cmd::View(mode) => CommandId::with_argument("View", mode.as_str()),
            Cmd::Zoom(zoom) => CommandId::with_argument("Zoom", zoom == ZoomStep::In),
            Cmd::ForView(cmd) => return crate::app::views::registry().command(cmd).map(|spec| spec.key.clone()),
            Cmd::CompareMode(mode) => CommandId::with_argument("CompareMode", compare_mode_name(mode)),
            Cmd::SortBy(key) => CommandId::with_argument("SortBy", sort_key_name(key)),
            Cmd::SortDirection(direction) => {
                CommandId::with_argument("SortDescending", direction == SortDirection::Descending)
            }
            Cmd::FolderPlacement(placement) => CommandId::with_argument("FolderPlacement", placement_name(placement)),
            Cmd::GroupBy(group) => CommandId::with_argument("GroupBy", group_name(group)),
            Cmd::SwitchTab(slot) => CommandId::with_argument("SwitchTab", slot.number()),
            Cmd::NewWindow => CommandId::new("NewWindow"),
            Cmd::NewTab => CommandId::new("NewTab"),
            Cmd::ReopenClosedWindow => CommandId::new("ReopenClosedWindow"),
            Cmd::NewFolder => CommandId::new("NewFolder"),
            Cmd::NewTextDocument => CommandId::new("NewTextDocument"),
            Cmd::Open => CommandId::new("Open"),
            Cmd::OpenInNewTab => CommandId::new("OpenInNewTab"),
            Cmd::OpenInNewTabGroup => CommandId::new("OpenInNewTabGroup"),
            Cmd::OpenInNewWindow => CommandId::new("OpenInNewWindow"),
            Cmd::OpenFileLocation => CommandId::new("OpenFileLocation"),
            Cmd::OpenLinkTarget => CommandId::new("OpenLinkTarget"),
            Cmd::OpenInTerminal => CommandId::new("OpenInTerminal"),
            Cmd::CreateShortcut => CommandId::new("CreateShortcut"),
            Cmd::OpenWith => CommandId::new("OpenWith"),
            Cmd::RunAsAdmin => CommandId::new("RunAsAdmin"),
            Cmd::QuickLook => CommandId::new("QuickLook"),
            Cmd::ExtractHere => CommandId::new("ExtractHere"),
            Cmd::ExtractTo => CommandId::new("ExtractTo"),
            Cmd::CompressToZip => CommandId::new("CompressToZip"),
            Cmd::OpenInSystemFileManager => CommandId::new("OpenInSystemFileManager"),
            Cmd::Properties => CommandId::new("Properties"),
            Cmd::ShowMoreOptions => CommandId::new("ShowMoreOptions"),
            Cmd::CloseWindow => CommandId::new("CloseWindow"),
            Cmd::Exit => CommandId::new("Exit"),
            Cmd::Undo => CommandId::new("Undo"),
            Cmd::Redo => CommandId::new("Redo"),
            Cmd::Cut => CommandId::new("Cut"),
            Cmd::Copy => CommandId::new("Copy"),
            Cmd::Paste => CommandId::new("Paste"),
            Cmd::PasteIntoFolder => CommandId::new("PasteIntoFolder"),
            Cmd::CopyToOtherHalf => CommandId::new("CopyToOtherHalf"),
            Cmd::MoveToOtherHalf => CommandId::new("MoveToOtherHalf"),
            Cmd::CopyTo => CommandId::new("CopyTo"),
            Cmd::MoveTo => CommandId::new("MoveTo"),
            Cmd::AddToShelf => CommandId::new("AddToShelf"),
            Cmd::ShelfCopyHere => CommandId::new("ShelfCopyHere"),
            Cmd::ShelfMoveHere => CommandId::new("ShelfMoveHere"),
            Cmd::ClearShelf => CommandId::new("ClearShelf"),
            Cmd::ShowShelf => CommandId::new("ShowShelf"),
            Cmd::PinShelf => CommandId::new("PinShelf"),
            Cmd::Rename => CommandId::new("Rename"),
            Cmd::RenameMultiple => CommandId::new("RenameMultiple"),
            Cmd::Delete => CommandId::new("Delete"),
            Cmd::DeletePermanently => CommandId::new("DeletePermanently"),
            Cmd::RestoreFromTrash => CommandId::new("RestoreFromTrash"),
            Cmd::EmptyTrash => CommandId::new("EmptyTrash"),
            Cmd::ShowJobs => CommandId::new("ShowJobs"),
            Cmd::SelectAll => CommandId::new("SelectAll"),
            Cmd::SelectNone => CommandId::new("SelectNone"),
            Cmd::InvertSelection => CommandId::new("InvertSelection"),
            Cmd::SelectByPattern => CommandId::new("SelectByPattern"),
            Cmd::SelectDifferences => CommandId::new("SelectDifferences"),
            Cmd::ReplaceWithHardLinks => CommandId::new("ReplaceWithHardLinks"),
            Cmd::CopyPath => CommandId::new("CopyPath"),
            Cmd::CopyName => CommandId::new("CopyName"),
            Cmd::NewTag => CommandId::new("NewTag"),
            Cmd::EditTags => CommandId::new("EditTags"),
            Cmd::HiddenItems => CommandId::new("HiddenItems"),
            Cmd::ShowThumbnails => CommandId::new("ShowThumbnails"),
            Cmd::AlternatingRows => CommandId::new("AlternatingRows"),
            Cmd::SplitView => CommandId::new("SplitView"),
            Cmd::FocusOtherHalf => CommandId::new("FocusOtherHalf"),
            Cmd::CompareLists => CommandId::new("CompareLists"),
            Cmd::CompareIgnoreHour => CommandId::new("CompareIgnoreHour"),
            Cmd::CompareSubfolders => CommandId::new("CompareSubfolders"),
            Cmd::CompareNavigateTogether => CommandId::new("CompareNavigateTogether"),
            Cmd::PreviewPane => CommandId::new("PreviewPane"),
            Cmd::Sidebar => CommandId::new("Sidebar"),
            Cmd::StatusBar => CommandId::new("StatusBar"),
            Cmd::CommandBar => CommandId::new("CommandBar"),
            Cmd::AlwaysShowMenuBar => CommandId::new("AlwaysShowMenuBar"),
            Cmd::FullScreen => CommandId::new("FullScreen"),
            Cmd::FullScreenCycle => CommandId::new("FullScreenCycle"),
            Cmd::CalculateFolderSizes => CommandId::new("CalculateFolderSizes"),
            Cmd::SizeColumnsToFit => CommandId::new("SizeColumnsToFit"),
            Cmd::SaveFolderView => CommandId::new("SaveFolderView"),
            Cmd::ForgetFolderView => CommandId::new("ForgetFolderView"),
            Cmd::Refresh => CommandId::new("Refresh"),
            Cmd::Back => CommandId::new("Back"),
            Cmd::Forward => CommandId::new("Forward"),
            Cmd::ParentFolder => CommandId::new("ParentFolder"),
            Cmd::EnterAddress => CommandId::new("EnterAddress"),
            Cmd::PasteAndGo => CommandId::new("PasteAndGo"),
            Cmd::RecentFolders => CommandId::new("RecentFolders"),
            Cmd::OpenTrash => CommandId::new("OpenTrash"),
            Cmd::RecentFiles => CommandId::new("RecentFiles"),
            Cmd::QuickJump => CommandId::new("QuickJump"),
            Cmd::CommandPalette => CommandId::new("CommandPalette"),
            Cmd::FocusNextPane => CommandId::new("FocusNextPane"),
            Cmd::FocusPreviousPane => CommandId::new("FocusPreviousPane"),
            Cmd::Filter => CommandId::new("Filter"),
            Cmd::SearchSubfolders => CommandId::new("SearchSubfolders"),
            Cmd::SearchContents => CommandId::new("SearchContents"),
            Cmd::NewSavedSearch => CommandId::new("NewSavedSearch"),
            Cmd::EditSavedSearch => CommandId::new("EditSavedSearch"),
            Cmd::DeleteSavedSearch => CommandId::new("DeleteSavedSearch"),
            Cmd::CloseTab => CommandId::new("CloseTab"),
            Cmd::ReopenClosedTab => CommandId::new("ReopenClosedTab"),
            Cmd::DuplicateTab => CommandId::new("DuplicateTab"),
            Cmd::PinTab => CommandId::new("PinTab"),
            Cmd::NextTab => CommandId::new("NextTab"),
            Cmd::PreviousTab => CommandId::new("PreviousTab"),
            Cmd::ListAllTabs => CommandId::new("ListAllTabs"),
            Cmd::TabSessions => CommandId::new("TabSessions"),
            Cmd::MoveTabToNewWindow => CommandId::new("MoveTabToNewWindow"),
            Cmd::CloseOtherTabs => CommandId::new("CloseOtherTabs"),
            Cmd::CloseTabsToRight => CommandId::new("CloseTabsToRight"),
            Cmd::AddTabToNewGroup => CommandId::new("AddTabToNewGroup"),
            Cmd::RemoveTabFromGroup => CommandId::new("RemoveTabFromGroup"),
            Cmd::RenameTabGroup => CommandId::new("RenameTabGroup"),
            Cmd::ToggleShell => CommandId::new("ToggleShell"),
            Cmd::NewShell => CommandId::new("NewShell"),
            Cmd::NewShellTab => CommandId::new("NewShellTab"),
            Cmd::ShellsBelow => CommandId::new("ShellsBelow"),
            Cmd::RestartShell => CommandId::new("RestartShell"),
            Cmd::CloseShell => CommandId::new("CloseShell"),
            Cmd::MoveShellToTab => CommandId::new("MoveShellToTab"),
            Cmd::MoveShellToFolderTab => CommandId::new("MoveShellToFolderTab"),
            Cmd::RestartAsAdmin => CommandId::new("RestartAsAdmin"),
            Cmd::ShellAsOtherUser => CommandId::new("ShellAsOtherUser"),
            Cmd::ClearScrollback => CommandId::new("ClearScrollback"),
            Cmd::ToggleFavorite => CommandId::new("ToggleFavorite"),
            Cmd::AddToFavorites => CommandId::new("AddToFavorites"),
            Cmd::RemoveFromFavorites => CommandId::new("RemoveFromFavorites"),
            Cmd::Settings => CommandId::new("Settings"),
            Cmd::EditCustomCommands => CommandId::new("EditCustomCommands"),
            Cmd::DiskUsage => CommandId::new("DiskUsage"),
            Cmd::CompareFiles => CommandId::new("CompareFiles"),
            Cmd::ConnectToServer => CommandId::new("ConnectToServer"),
            Cmd::DisconnectServer => CommandId::new("DisconnectServer"),
            Cmd::NewSyncPair => CommandId::new("NewSyncPair"),
            Cmd::SyncNow => CommandId::new("SyncNow"),
            Cmd::CloudSettings => CommandId::new("CloudSettings"),
            Cmd::KeyboardShortcuts => CommandId::new("KeyboardShortcuts"),
            Cmd::CheckForUpdates => CommandId::new("CheckForUpdates"),
            Cmd::About => CommandId::new("About"),
        })
    }
}

/// The palette position a folder color is stored with (255: no color).
fn color_position(color: Option<PaletteColor>) -> u8 {
    match color {
        Some(PaletteColor::Red) => 0,
        Some(PaletteColor::Orange) => 1,
        Some(PaletteColor::Yellow) => 2,
        Some(PaletteColor::Green) => 3,
        Some(PaletteColor::Teal) => 4,
        Some(PaletteColor::Blue) => 5,
        Some(PaletteColor::Purple) => 6,
        Some(PaletteColor::Pink) => 7,
        Some(PaletteColor::Gray) => 8,
        None => u8::MAX,
    }
}

fn keep_name(keep: Keep) -> &'static str {
    match keep {
        Keep::Oldest => "Oldest",
        Keep::Newest => "Newest",
        Keep::ShortestPath => "ShortestPath",
        Keep::OriginalName => "OriginalName",
        Keep::FirstInList => "FirstInList",
    }
}

fn compare_mode_name(mode: CompareMode) -> &'static str {
    match mode {
        CompareMode::Fast => "Fast",
        CompareMode::Content => "Content",
        CompareMode::Size => "Size",
    }
}

/// The column a sort key sorts by: its id is the key's name.
pub(crate) fn sort_column(key: SortKey) -> ColumnId {
    ColumnId::intern(sort_key_name(key)).unwrap_or(ColumnId::NAME)
}

/// The sort key of column `column` (Name for a column without one).
pub(crate) fn sort_key_of(column: ColumnId) -> SortKey {
    const KEYS: [SortKey; 9] = [
        SortKey::Name,
        SortKey::Modified,
        SortKey::Type,
        SortKey::Size,
        SortKey::Created,
        SortKey::Accessed,
        SortKey::Changed,
        SortKey::Compare,
        SortKey::Tags,
    ];
    KEYS.into_iter().find(|&key| sort_key_name(key) == column.as_str()).unwrap_or(SortKey::Name)
}

fn sort_key_name(key: SortKey) -> &'static str {
    match key {
        SortKey::Name => "Name",
        SortKey::Modified => "Modified",
        SortKey::Type => "Type",
        SortKey::Size => "Size",
        SortKey::Created => "Created",
        SortKey::Accessed => "Accessed",
        SortKey::Changed => "Changed",
        SortKey::Compare => "Compare",
        SortKey::Tags => "Tags",
    }
}

fn placement_name(placement: FolderPlacement) -> &'static str {
    match placement {
        FolderPlacement::First => "First",
        FolderPlacement::Last => "Last",
    }
}

fn group_name(group: GroupBy) -> &'static str {
    match group {
        GroupBy::None => "None",
        GroupBy::Type => "Type",
        GroupBy::Modified => "Modified",
        GroupBy::Size => "Size",
        GroupBy::Created => "Created",
        GroupBy::Accessed => "Accessed",
        GroupBy::Changed => "Changed",
        GroupBy::Tags => "Tags",
        GroupBy::Duplicates => "Duplicates",
    }
}
