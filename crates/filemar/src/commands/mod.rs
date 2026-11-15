//! Central command registry (`PLAN.md` §2.1). Every function of the app is a [`Command`]; the menu bar, the command
//! palette, shortcuts, tooltips and (later) context menus and the shortcut settings all read this table.
//!
//! What a command *does* lives in the app (`app::commands`); this module only describes it.

pub mod key;
pub mod keymap;
mod table;

pub use table::{ALIASES, COMMANDS};

use filemar_core::listing::sort::SortKey;
use filemar_core::settings::{Theme, ViewMode};
use filemar_core::tr_mark;
use key::{Key, KeyboardShortcut, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmd {
    // File
    NewWindow,
    NewTab,
    ReopenClosedWindow,
    NewFolder,
    NewTextDocument,
    Open,
    OpenInNewTab,
    /// The selected folders as new tabs in a new tab group (its name is asked for).
    OpenInNewTabGroup,
    /// The selected folders (or the shown one) in new windows.
    OpenInNewWindow,
    /// A search result's folder with the item selected.
    OpenFileLocation,
    /// The selected symbolic link's target, shown selected in its folder.
    OpenLinkTarget,
    /// The system's terminal in the selected folder or the shown one.
    OpenInTerminal,
    /// Shortcuts (Windows `.lnk`) or symbolic links to the selected items, in the shown folder.
    CreateShortcut,
    OpenWith,
    RunAsAdmin,
    QuickLook,
    ExtractHere,
    ExtractTo,
    CompressToZip,
    OpenInSystemFileManager,
    Properties,
    /// The system's own context menu (Windows "Show more options").
    ShowMoreOptions,
    CloseWindow,
    Exit,
    // Edit
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    /// Symbolic / hard links to the files on the clipboard, in the shown folder.
    PasteAsLink,
    PasteAsHardLink,
    /// Paste into the selected folder (context menu of a folder).
    PasteIntoFolder,
    CopyToSecondList,
    MoveToSecondList,
    Rename,
    RenameMultiple,
    Delete,
    DeletePermanently,
    /// The selected items of the trash go back where they were.
    RestoreFromTrash,
    EmptyTrash,
    ShowFileOperations,
    SelectAll,
    InvertSelection,
    /// Select / deselect the items matching a name pattern (`*.jpg`).
    SelectByPattern,
    DeselectByPattern,
    /// Select what differs from the other list (while comparing).
    SelectDifferences,
    CopyPath,
    /// Copy path variants (Edit → Copy path as).
    CopyPathAs(filemar_core::copy_path::PathFormat),
    /// Hash of the selected files to the clipboard (algorithm from the settings).
    CopyHash,
    /// Color of the selected folders: index into `folder_colors::PALETTE`, [`NO_FOLDER_COLOR`] removes it.
    FolderColor(u8),
    // View
    View(ViewMode),
    /// One zoom step (`true` = larger): the icon size of the current view (FileMan cycles the views, PLAN.md §1.2).
    Zoom(bool),
    HiddenItems,
    ShowThumbnails,
    /// Git status of repository folders (setting `git_status`; off: git never runs).
    GitStatus,
    SecondList,
    /// Mark what differs between the two lists.
    CompareLists,
    PreviewPane,
    Sidebar,
    StatusBar,
    CommandBar,
    AlwaysShowMenuBar,
    Theme(Theme),
    FullScreen,
    /// Shift+F11: window → full screen with the tab bar → full screen with the current tab only.
    FullScreenCycle,
    /// Sort the lists by this key.
    SortBy(SortKey),
    /// Sort direction: `true` = descending.
    SortDescending(bool),
    /// Groups of the details view.
    GroupBy(filemar_core::listing::group::GroupBy),
    CalculateFolderSizes,
    Refresh,
    // Go
    Back,
    Forward,
    ParentFolder,
    EnterAddress,
    RecentFolders,
    /// The recycle bin / trash as a folder.
    OpenTrash,
    /// Recently opened files (a filtered quick jump).
    RecentFiles,
    QuickJump,
    CommandPalette,
    /// F6 / Shift+F6: the focus moves address bar → filter → navigation pane → file list → shell (and back).
    FocusNextPane,
    FocusPreviousPane,
    Filter,
    SearchSubfolders,
    SearchContents,
    // Tabs
    CloseTab,
    ReopenClosedTab,
    DuplicateTab,
    /// Pin or unpin the active tab.
    PinTab,
    NextTab,
    PreviousTab,
    /// Ctrl+1 … Ctrl+8 show that tab, Ctrl+9 the last one.
    SwitchTab(u8),
    ListAllTabs,
    /// Save and open tab sessions.
    TabSessions,
    MoveTabToNewWindow,
    CloseOtherTabs,
    CloseTabsToRight,
    AddTabToNewGroup,
    RemoveTabFromGroup,
    /// Name and color of the active tab's group.
    RenameTabGroup,
    // Shell
    ToggleShell,
    NewShell,
    NewShellTab,
    ShellsBelow,
    ShellFollowsFolder,
    RestartShell,
    CloseShell,
    MoveShellToTab,
    /// A shell of a shell tab goes back to a folder tab (of its folder, else the neighbor).
    MoveShellToFolderTab,
    /// Windows: restart filemar with administrator rights (tabs are kept), for elevated shells.
    RestartAsAdmin,
    /// Windows: the default shell as another user, in a console of its own.
    ShellAsOtherUser,
    ClearScrollback,
    // Favorites, Tools, Help
    ToggleFavorite,
    /// The selected files and folders become favorites / stop being favorites.
    AddToFavorites,
    RemoveFromFavorites,
    Settings,
    /// Settings → Custom commands.
    EditCustomCommands,
    /// Treemap of the folder's disk usage.
    DiskUsage,
    /// Linux: connect a server share by address (GVFS).
    ConnectToServer,
    /// Windows: the system's "Map network drive" dialog.
    MapNetworkDrive,
    /// Windows: the system's "Disconnect network drive" dialog.
    DisconnectNetworkDrive,
    KeyboardShortcuts,
    CheckForUpdates,
    About,
}

/// Commands this platform (or this process) cannot run, set once at start.
static UNAVAILABLE: std::sync::OnceLock<Vec<Cmd>> = std::sync::OnceLock::new();

/// The platform's name of the trash ("Recycle Bin" on Windows), set once at start.
static TRASH_NAME: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// Hides the commands the platform cannot run (call once at start).
pub fn set_platform(platform: &dyn filemar_platform::Platform) {
    let _ = TRASH_NAME.set(platform.capabilities().trash_name);
    let caps = platform.capabilities();
    let mut unavailable = Vec::new();
    if !caps.run_as_admin {
        unavailable.extend([Cmd::RestartAsAdmin, Cmd::ShellAsOtherUser, Cmd::RunAsAdmin]);
    } else if platform.is_elevated() {
        unavailable.push(Cmd::RestartAsAdmin);
    }
    if !caps.connect_server {
        unavailable.push(Cmd::ConnectToServer);
    }
    if !caps.network_dialogs {
        unavailable.extend([Cmd::MapNetworkDrive, Cmd::DisconnectNetworkDrive]);
    }
    if filemar_core::copy_path::PathStyle::native() == filemar_core::copy_path::PathStyle::Unix {
        unavailable.push(Cmd::CopyPathAs(filemar_core::copy_path::PathFormat::ForwardSlashes));
    }
    let _ = UNAVAILABLE.set(unavailable);
}

/// [`Cmd::FolderColor`] value that removes the color.
pub const NO_FOLDER_COLOR: u8 = u8::MAX;

impl Cmd {
    /// The color a [`Cmd::FolderColor`] command gives (menus show it as a dot); `None` for every other command.
    pub fn folder_color(self) -> Option<filemar_core::folder_colors::Rgb> {
        match self {
            Cmd::FolderColor(i) if i != NO_FOLDER_COLOR => {
                filemar_core::folder_colors::PALETTE.get(i as usize).map(|(_, c)| *c)
            }
            _ => None,
        }
    }
}

/// Top-level menus of the menu bar, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    File,
    Edit,
    View,
    Go,
    Tabs,
    Shell,
    Favorites,
    Tools,
    Help,
}

impl Menu {
    pub const ALL: [Menu; 9] = [
        Menu::File,
        Menu::Edit,
        Menu::View,
        Menu::Go,
        Menu::Tabs,
        Menu::Shell,
        Menu::Favorites,
        Menu::Tools,
        Menu::Help,
    ];

    /// The menu's name in the UI language.
    pub fn label(self) -> &'static str {
        filemar_core::i18n::t(match self {
            Menu::File => tr_mark!("File"),
            Menu::Edit => tr_mark!("Edit"),
            Menu::View => tr_mark!("View"),
            Menu::Go => tr_mark!("Go"),
            Menu::Tabs => tr_mark!("Tabs"),
            Menu::Shell => tr_mark!("Shell"),
            Menu::Favorites => tr_mark!("Favorites"),
            Menu::Tools => tr_mark!("Tools"),
            Menu::Help => tr_mark!("Help"),
        })
    }
}

pub struct Command {
    pub id: Cmd,
    /// US English label (the translation key, see [`Command::text`]).
    pub label: &'static str,
    /// Shortcut unless the user changed it ([`keymap`]).
    pub default_shortcut: Option<KeyboardShortcut>,
    pub menu: Menu,
    /// Commands of one group stand together; a separator divides groups.
    pub group: u8,
    /// Shown in this submenu of [`Self::menu`] instead of directly in it.
    pub submenu: Option<&'static str>,
    /// Implemented. Commands of later phases are registered (ids, shortcuts reserved) but hidden until then.
    pub ready: bool,
}

/// [`Command::get`]'s answer for an id that is not in the table.
static MISSING: Command = Command {
    id: Cmd::CommandPalette,
    label: "",
    default_shortcut: None,
    menu: Menu::Help,
    group: 0,
    submenu: None,
    ready: false,
};

impl Command {
    /// The command for `id`. A parametrized id without an entry (a bug; the test
    /// `every_parametrized_command_is_in_the_table` walks them) gets a hidden placeholder instead of a panic: no
    /// label, no shortcut, never shown.
    pub fn get(id: Cmd) -> &'static Command {
        match keymap::index(id) {
            Some(i) => &COMMANDS[i],
            None => {
                debug_assert!(false, "{id:?} is not in the command table");
                &MISSING
            }
        }
    }

    /// The label in the UI language (the trash commands use the platform's name of the trash).
    pub fn text(&self) -> &'static str {
        let recycle_bin = TRASH_NAME.get() == Some(&"Recycle Bin");
        filemar_core::i18n::t(match self.id {
            Cmd::OpenTrash if recycle_bin => tr_mark!("Recycle Bin"),
            Cmd::EmptyTrash if recycle_bin => tr_mark!("Empty Recycle Bin"),
            _ => self.label,
        })
    }

    /// The submenu's name in the UI language.
    pub fn submenu_text(&self) -> Option<&'static str> {
        self.submenu.map(filemar_core::i18n::t)
    }

    /// Shown in menus, the palette and the shortcut list: implemented, and possible on this platform.
    pub fn shown(&self) -> bool {
        self.ready && !UNAVAILABLE.get().is_some_and(|u| u.contains(&self.id))
    }

    /// The shortcut in effect, as the user reads it (without the second list, see [`Self::shortcut_label_in`]).
    pub fn shortcut_label(&self) -> Option<String> {
        self.shortcut_label_in(false)
    }

    /// The shortcut that runs the command while the second list is shown (`second`) or not: F5 belongs to
    /// "Copy to second list" in one state and to "Refresh" in the other.
    pub fn shortcut_label_in(&self, second: bool) -> Option<String> {
        keymap::applying(self.id, second).map(keymap::label)
    }
}

/// `text` and the shortcut that runs `cmd` now, from the keymap (a tooltip: "Open  Enter"); `text` alone when the
/// command has no shortcut.
pub fn with_shortcut(text: &str, cmd: Cmd) -> String {
    match Command::get(cmd).shortcut_label() {
        Some(keys) => format!("{text}  {keys}"),
        None => text.to_owned(),
    }
}

/// The command a second shortcut ([`ALIASES`]: Ctrl+F4, F3, Ctrl+R …) stands for: only while that command keeps its
/// default shortcut and no command took the keys.
pub fn alias_command(shortcut: KeyboardShortcut) -> Option<&'static Command> {
    if keymap::command_for(shortcut).is_some() {
        return None;
    }
    ALIASES
        .iter()
        .filter(|(_, alias)| *alias == shortcut)
        .map(|(cmd, _)| Command::get(*cmd))
        .find(|c| c.shown() && keymap::shortcut(c.id) == c.default_shortcut)
}

pub(crate) const fn key(k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(Modifiers::NONE, k))
}
pub(crate) const fn ctrl(k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(Modifiers::CTRL, k))
}
pub(crate) const fn ctrl_shift(k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), k))
}
pub(crate) const fn alt(k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(Modifiers::ALT, k))
}
pub(crate) const fn shift(k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(Modifiers::SHIFT, k))
}
