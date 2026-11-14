//! What a command is about (API 0.9, a plugin's level): the shown folder and its items – offered in a plugin's
//! level only when the level's profile names it – or the window, its tabs and panes and filemar itself, offered
//! everywhere. The match has no catch-all, so every new command is sorted in here.

use super::Cmd;

/// Whether `cmd` is about the shown folder or its items, so a plugin's level offers it only when its profile names
/// it.
pub fn about_level(cmd: Cmd) -> bool {
    match cmd {
        Cmd::NewWindow
        | Cmd::NewTab
        | Cmd::ReopenClosedWindow
        | Cmd::CloseWindow
        | Cmd::Exit
        | Cmd::Undo
        | Cmd::Redo
        | Cmd::ShowFileOperations
        | Cmd::SecondList
        | Cmd::Sidebar
        | Cmd::StatusBar
        | Cmd::CommandBar
        | Cmd::AlwaysShowMenuBar
        | Cmd::Theme(_)
        | Cmd::FullScreen
        | Cmd::FullScreenCycle
        | Cmd::Back
        | Cmd::Forward
        | Cmd::ParentFolder
        | Cmd::EnterAddress
        | Cmd::RecentFolders
        | Cmd::OpenTrash
        | Cmd::RecentFiles
        | Cmd::QuickJump
        | Cmd::CommandPalette
        | Cmd::FocusNextPane
        | Cmd::FocusPreviousPane
        | Cmd::CloseTab
        | Cmd::ReopenClosedTab
        | Cmd::DuplicateTab
        | Cmd::PinTab
        | Cmd::NextTab
        | Cmd::PreviousTab
        | Cmd::SwitchTab(_)
        | Cmd::ListAllTabs
        | Cmd::TabSessions
        | Cmd::MoveTabToNewWindow
        | Cmd::CloseOtherTabs
        | Cmd::CloseTabsToRight
        | Cmd::AddTabToNewGroup
        | Cmd::RemoveTabFromGroup
        | Cmd::ToggleShell
        | Cmd::NewShell
        | Cmd::NewShellTab
        | Cmd::ShellsBelow
        | Cmd::ShellFollowsFolder
        | Cmd::RestartShell
        | Cmd::CloseShell
        | Cmd::MoveShellToTab
        | Cmd::MoveShellToFolderTab
        | Cmd::RestartAsAdmin
        | Cmd::ShellAsOtherUser
        | Cmd::ClearScrollback
        | Cmd::Settings
        | Cmd::EditCustomCommands
        | Cmd::ConnectToServer
        | Cmd::MapNetworkDrive
        | Cmd::DisconnectNetworkDrive
        | Cmd::KeyboardShortcuts
        | Cmd::CheckForUpdates
        | Cmd::About => false,
        Cmd::NewFolder
        | Cmd::NewTextDocument
        | Cmd::Save
        | Cmd::AllowEditing
        | Cmd::Open
        | Cmd::OpenInNewTab
        | Cmd::OpenInNewWindow
        | Cmd::OpenFileLocation
        | Cmd::OpenLinkTarget
        | Cmd::OpenInTerminal
        | Cmd::CreateShortcut
        | Cmd::OpenWith
        | Cmd::RunAsAdmin
        | Cmd::QuickLook
        | Cmd::ExtractHere
        | Cmd::ExtractTo
        | Cmd::CompressToZip
        | Cmd::OpenInSystemFileManager
        | Cmd::Properties
        | Cmd::ShowMoreOptions
        | Cmd::Cut
        | Cmd::Copy
        | Cmd::Paste
        | Cmd::PasteAsLink
        | Cmd::PasteAsHardLink
        | Cmd::PasteIntoFolder
        | Cmd::CopyToSecondList
        | Cmd::MoveToSecondList
        | Cmd::Rename
        | Cmd::RenameMultiple
        | Cmd::Delete
        | Cmd::DeletePermanently
        | Cmd::RestoreFromTrash
        | Cmd::EmptyTrash
        | Cmd::SelectAll
        | Cmd::InvertSelection
        | Cmd::SelectByPattern
        | Cmd::DeselectByPattern
        | Cmd::CopyPath
        | Cmd::CopyPathAs(_)
        | Cmd::CopyHash
        | Cmd::FolderColor(_)
        | Cmd::View(_)
        | Cmd::Zoom(_)
        | Cmd::HiddenItems
        | Cmd::ShowThumbnails
        | Cmd::PreviewPane
        | Cmd::SortBy(_)
        | Cmd::SortDescending(_)
        | Cmd::GroupBy(_)
        | Cmd::CalculateFolderSizes
        | Cmd::Refresh
        | Cmd::Filter
        | Cmd::SearchSubfolders
        | Cmd::SearchContents
        | Cmd::ToggleFavorite
        | Cmd::AddToFavorites
        | Cmd::RemoveFromFavorites
        | Cmd::DiskUsage => true,
    }
}

/// Whether `cmd` works on the selected items, so a plugin's command that takes it over runs only while something is
/// selected.
pub fn about_selection(cmd: Cmd) -> bool {
    matches!(
        cmd,
        Cmd::Open
            | Cmd::OpenInNewTab
            | Cmd::OpenInNewWindow
            | Cmd::OpenFileLocation
            | Cmd::OpenLinkTarget
            | Cmd::OpenWith
            | Cmd::RunAsAdmin
            | Cmd::QuickLook
            | Cmd::ExtractHere
            | Cmd::ExtractTo
            | Cmd::CompressToZip
            | Cmd::CreateShortcut
            | Cmd::Cut
            | Cmd::Copy
            | Cmd::PasteIntoFolder
            | Cmd::CopyToSecondList
            | Cmd::MoveToSecondList
            | Cmd::Rename
            | Cmd::RenameMultiple
            | Cmd::Delete
            | Cmd::DeletePermanently
            | Cmd::RestoreFromTrash
            | Cmd::CopyHash
            | Cmd::FolderColor(_)
            | Cmd::AddToFavorites
            | Cmd::RemoveFromFavorites
    )
}

/// Whether `cmd` acts on the list's items – the selected ones, all of them or new ones –, so its shortcut does not
/// reach the list while a plugin's surface has the keyboard (API 0.9).
pub fn about_items(cmd: Cmd) -> bool {
    about_selection(cmd)
        || matches!(
            cmd,
            Cmd::NewFolder
                | Cmd::NewTextDocument
                | Cmd::Paste
                | Cmd::PasteAsLink
                | Cmd::PasteAsHardLink
                | Cmd::SelectAll
                | Cmd::InvertSelection
                | Cmd::SelectByPattern
                | Cmd::DeselectByPattern
                | Cmd::CopyPath
                | Cmd::CopyPathAs(_)
                | Cmd::Properties
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{COMMANDS, keymap};

    /// The file set's commands of the plugin API are filemar's ids, each about a level.
    #[test]
    fn the_sdk_file_commands_are_level_commands_of_filemar() {
        for id in filemar_plugin_api::files::COMMANDS {
            let command = COMMANDS.iter().find(|c| keymap::id(c.id) == *id);
            assert!(command.is_some_and(|c| about_level(c.id)), "{id}");
        }
    }

    #[test]
    fn commands_about_the_selection_are_about_the_level() {
        assert!(COMMANDS.iter().filter(|c| about_selection(c.id)).all(|c| about_level(c.id)));
        assert!(!about_level(Cmd::NewTab) && about_level(Cmd::NewFolder) && !about_selection(Cmd::NewFolder));
        assert!(COMMANDS.iter().filter(|c| about_items(c.id)).all(|c| about_level(c.id)));
        assert!(about_items(Cmd::Delete) && about_items(Cmd::SelectAll) && !about_items(Cmd::PreviewPane));
    }
}
