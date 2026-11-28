//! The command ids ([`Cmd`]), the menus of the menu bar and the shortcut helpers the command table is written with.

use crate::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_core::settings::ViewMode;
use filemar_fs::listing::{FolderPlacement, SortKey};
use filemar_i18n::tr_mark;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Cmd {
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
    /// Paste into the selected folder (context menu of a folder).
    PasteIntoFolder,
    CopyToOtherHalf,
    MoveToOtherHalf,
    /// The selection to a folder chosen in a dialog.
    CopyTo,
    MoveTo,
    /// The selection goes on the shelf, collected from any folders.
    AddToShelf,
    /// Everything on the shelf is copied / moved into the shown folder as one operation; the shelf empties.
    ShelfCopyHere,
    ShelfMoveHere,
    ClearShelf,
    /// The shelf's flyout opens or closes (a pinned shelf is unpinned).
    ShowShelf,
    /// The shelf becomes a panel in the right column, below the preview pane (again: a flyout).
    PinShelf,
    Rename,
    RenameMultiple,
    Delete,
    DeletePermanently,
    /// The selected items of the trash go back where they were.
    RestoreFromTrash,
    EmptyTrash,
    /// The jobs view: every file operation in a tab.
    ShowJobs,
    SelectAll,
    SelectNone,
    InvertSelection,
    /// Select or deselect the items matching a name pattern (`*.jpg`); the dialog chooses which.
    SelectByPattern,
    /// Select what differs from the other list (while comparing).
    SelectDifferences,
    /// In a compare view: every duplicate but the file this rule keeps per group.
    SelectDuplicates(filemar_fs::compare::Keep),
    /// In a compare view: the selected duplicates become hard links to the files kept from their groups.
    ReplaceWithHardLinks,
    /// The next / previous item that differs from the other list (`true` = next).
    GoToDifference(bool),
    /// Copy what differs into the other list's folder (`true`: from the left list to the right one).
    CopyDifferences(bool),
    CopyPath,
    /// The names of the selected items (or of the shown folder) to the clipboard.
    CopyName,
    /// Color of the selected folders: index into `folder_colors::PALETTE`, [`NO_FOLDER_COLOR`] removes it.
    FolderColor(u8),
    /// Adds the tag at this position of the tag list (1–9) to the selection, or removes it when every selected item
    /// carries it.
    ToggleTag(u8),
    /// A new tag (name and color), given to the selection.
    NewTag,
    /// The settings page of the tag list.
    EditTags,
    // View
    View(ViewMode),
    /// One zoom step (`true` = larger): the icon size of the current view.
    Zoom(bool),
    /// The timeline runs from top to bottom (else from left to right).
    TimelineVertical,
    /// The metro map hangs from top to bottom (a setting, like the timeline's direction).
    MetroVertical,
    /// Which date of the files the calendar heatmap counts (a setting).
    CalendarDate(filemar_scenes::calendar::DateKind),
    /// The landscape's camera flies high above the shown folder and looks straight down like at a map (again:
    /// back to the overview).
    LandscapeBirdsEye,
    /// The FSN view shows none of the subfolders of the selected folders.
    FsnPrune,
    /// The FSN view shows the subfolders of the selected pruned folders again (of all pruned folders when none of
    /// them is selected).
    FsnUnprune,
    /// The FSN view shows its overview map (a setting).
    FsnMap,
    /// The FSN view flies to the next / previous match of its search and selects it (`true` = next).
    FsnMatch(bool),
    /// The first-person view's automap, inventory, "teleport to" an item and teleporters (favorite and recent
    /// folders) panels.
    FpsAutomap,
    FpsInventory,
    FpsFind,
    FpsTeleport,
    /// The first-person view picks the selection up into its inventory.
    FpsPickUp,
    /// The first-person view drops its inventory into the shown folder (`true` = move, else copy).
    FpsDrop(bool),
    /// The first-person view lets its inventory go (nothing happens to the files).
    FpsEmptyInventory,
    /// The platformer view's world map, overview, "warp to" an item, fast travel and backpack panels.
    PlatMap,
    PlatOverview,
    PlatFind,
    PlatTravel,
    PlatBackpack,
    /// The platformer view puts the selection into its backpack.
    PlatPickUp,
    /// The platformer view empties its backpack into the shown folder (`true` = move, else copy).
    PlatDrop(bool),
    /// The platformer view lets its backpack go (nothing happens to the files).
    PlatEmptyBackpack,
    /// The platformer view throws its backpack's files (else the selection) into the trash.
    PlatThrowAway,
    /// The platformer view shows problem files as critters (a setting).
    PlatCleanup,
    HiddenItems,
    ShowThumbnails,
    /// The details view shades every other row (a setting).
    AlternatingRows,
    SplitView,
    /// The other half of the shown split view takes the focus.
    FocusOtherHalf,
    /// Mark what differs between the two lists.
    CompareLists,
    /// How the two lists' files are told apart.
    CompareMode(filemar_fs::compare::CompareMode),
    /// Times one hour apart count as equal when comparing the two lists.
    CompareIgnoreHour,
    /// Folders of the same name compare by everything below them when comparing the two lists.
    CompareSubfolders,
    /// While comparing, the other list opens the same subfolder (or parent).
    CompareNavigateTogether,
    PreviewPane,
    Sidebar,
    StatusBar,
    CommandBar,
    AlwaysShowMenuBar,
    FullScreen,
    /// Shift+F11: window → full screen with the tab bar → full screen with the current tab only.
    FullScreenCycle,
    /// Sort the lists by this key.
    SortBy(SortKey),
    /// Sort direction: `true` = descending.
    SortDescending(bool),
    /// Folders before or after the files, in every list and view (a setting).
    FolderPlacement(FolderPlacement),
    /// Groups of the details view.
    GroupBy(filemar_fs::listing::GroupBy),
    CalculateFolderSizes,
    /// Every column of the details view gets its auto width again (forgets the sizes the user gave them).
    SizeColumnsToFit,
    /// The shown folder opens with the list's current look from now on (else it shows the look of the tab
    /// browsing into it); the button left of the favorite star.
    SaveFolderView,
    /// The shown folder forgets its saved look.
    ForgetFolderView,
    Refresh,
    // Go
    Back,
    Forward,
    ParentFolder,
    EnterAddress,
    /// The address on the clipboard is gone to at once (copied files: shown in their folder).
    PasteAndGo,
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
    /// A new saved search, filled in from the shown folder and its search.
    NewSavedSearch,
    /// The saved search the tab shows: edit it, delete it.
    EditSavedSearch,
    DeleteSavedSearch,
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
    /// Compare the selected files (two: identical or where they differ; more: duplicate groups).
    CompareFiles,
    /// Connect a server share by address (Windows WNet, Linux GVfs).
    ConnectToServer,
    /// Disconnect network drives and mounts, forget remembered servers.
    DisconnectServer,
    /// A new rsync sync pair (the selected folder, else the shown one, as its local folder).
    NewSyncPair,
    /// Runs the sync pair whose folder the list shows.
    SyncNow,
    /// Settings → Cloud.
    CloudSettings,
    KeyboardShortcuts,
    CheckForUpdates,
    About,
}

/// [`Cmd::FolderColor`] value that removes the color.
pub(crate) const NO_FOLDER_COLOR: u8 = u8::MAX;

impl Cmd {
    /// The color a [`Cmd::FolderColor`] command gives (menus show it as a dot); `None` for every other command.
    pub(crate) fn folder_color(self) -> Option<filemar_core::folder_colors::Rgb> {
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
pub(crate) enum Menu {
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
    pub(crate) const ALL: [Menu; 9] = [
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
    pub(crate) fn label(self) -> &'static str {
        filemar_i18n::t(match self {
            Menu::File => tr_mark!("common.file"),
            Menu::Edit => tr_mark!("cmd.edit"),
            Menu::View => tr_mark!("common.view"),
            Menu::Go => tr_mark!("cmd.go"),
            Menu::Tabs => tr_mark!("common.tabs"),
            Menu::Shell => tr_mark!("common.shell"),
            Menu::Favorites => tr_mark!("common.favorites"),
            Menu::Tools => tr_mark!("cmd.tools"),
            Menu::Help => tr_mark!("cmd.help"),
        })
    }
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
pub(crate) const fn ctrl_alt(k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::ALT), k))
}
pub(crate) const fn alt(k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(Modifiers::ALT, k))
}
pub(crate) const fn shift(k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(Modifiers::SHIFT, k))
}
