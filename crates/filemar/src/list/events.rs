//! What the list tells its tab or window ([`ListEvent`]), emitted through GPUI's events.

use super::FileList;
use super::Scope;
use filemar_core::undo::UndoEntry;
use filemar_fs::path::ItemLocation;
use filemar_fs::path::ItemPath;
use filemar_fs::path::LocalPath;
use filemar_fs::path::Place;
use gpui::{EventEmitter, Pixels, Point};

/// What the list tells its tab or window.
pub(crate) enum ListEvent {
    /// The list opened another place by itself (double click, Backspace, Enter): record it in the history.
    Navigated { from: Place, to: Place },
    /// The list shows this place (any reason; also when its read found it to be another kind of place).
    Shown(Place),
    /// The list's look changed (view, zoom, sort order, grouping, columns): its tab keeps it.
    LookChanged,
    /// Right click (or the Menu key) at this window position: the window shows the item context menu.
    ContextMenu(Point<Pixels>),
    /// Right click on the column header at this window position: show [`FileList::column_menu_entries`].
    ColumnMenu(Point<Pixels>),
    /// Open this place in a new tab (middle click, Ctrl+Enter).
    OpenInNewTab(Place),
    /// These files were opened (recent files).
    Opened(Vec<ItemPath>),
    /// Something the user can undo happened (rename, new folder).
    Undo(UndoEntry),
    /// Opening this many files at once waits for confirmation: ask, then call
    /// [`FileList::open_selected_confirmed`].
    ConfirmOpen(usize),
    /// The shown server folder needs a login the user gives (a password, a host key to accept).
    NeedsLogin(Place),
    /// The local copy of an opened server file was saved with changes: offer to upload it.
    RemoteEdited(crate::remote_files::RemoteCopy),
    /// A search should show its results in a new tab of this folder (setting "Search results in a new tab").
    SearchInNewTab { scope: Scope, recursive: bool, query: String },
    /// Copy or move these files into `target` (the first-person view's inventory dropped); `read_only`: some come
    /// from a folder they cannot be moved out of (an archive).
    Transfer { kind: filemar_fs::transfer::OpKind, sources: Vec<ItemLocation>, read_only: bool, target: Place },
    /// Move these files to the trash (the platformer view threw them away); `ask`: first ask, telling how many files
    /// and bytes they are.
    Trash { paths: Vec<LocalPath>, ask: Option<filemar_fs::transfer::Measured> },
    /// Alt was held for something in the list (the timeline's spotlight): released, it is no Alt alone that gives
    /// the menu bar the keyboard.
    AltUsed,
}

impl EventEmitter<ListEvent> for FileList {}
