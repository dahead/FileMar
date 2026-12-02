//! The parts that own commands: the command table's owner column names one for every entry (`table.rs`, no
//! default). The window routes a command with one `match` on its owner.

use super::Cmd;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    /// The preview pane and quick look.
    Preview,
    /// The status bar.
    StatusBar,
    /// The shelf's button, flyout and panel.
    Shelf,
    /// The command palette and quick jump.
    Palette,
    /// The search box, the filter field and the quick filter chips.
    Search,
    /// Comparing the two lists of a split view, and files.
    Compare,
    /// The popup menu, the menu bar and the command bar's drop-downs.
    Menus,
    /// The window's frame: full screen, the command bar, moving the keyboard between the panes.
    Frame,
    /// The navigation pane.
    Pane,
    /// Opening, closing and leaving windows.
    Link,
    /// The navigation bar: back, forward, up, typing an address, paste and go, recent folders.
    Navigator,
    /// The file operations: clipboard, paste, delete, undo and redo, archives, copying or moving into the other half
    /// or a typed folder, folder colors, the trash.
    Transfers,
    /// The tabs, the split view and the shells.
    Workspace,
    /// The modal dialogs: the settings pages.
    Dialogs,
    /// The active list: its commands and its views', the list settings, Copy path / name, the favorites and the
    /// item dialogs (Properties, Disk usage, Rename multiple, Select by pattern).
    List,
    /// Handing items to other programs: open with, the system's menu and file manager, terminal, shortcuts; the
    /// sync pairs, the tags, the saved searches and the servers.
    Items,
}

/// The part that owns `cmd`: the table's owner column.
pub(crate) fn owner(cmd: Cmd) -> Owner {
    super::Command::get(cmd).owner
}
