//! What the list tells its tab or window ([`ListEvent`]), emitted through GPUI's events.

use super::FileList;
use super::Scope;
use filemar_core::navigation::{HistoryStep, SearchStep};
use filemar_core::undo::UndoEntry;
use filemar_fs::path::Place;
use filemar_fs::server::RemotePath;
use filemar_view::view_cx::ViewEvent;
use gpui::{EventEmitter, Pixels, Point};

/// What the list tells its tab or window.
pub(crate) enum ListEvent {
    /// The list opened another place by itself (double click, Backspace, Enter), or a search typed into its box
    /// started in the folder it shows: record it in the history.
    Navigated { from: HistoryStep, to: HistoryStep },
    /// The list left the typed search `0` for the folder it searched below (its text was cleared, the scope set to
    /// filter): the history takes it as a step back to that folder.
    SearchLeft(SearchStep),
    /// The list shows this place (any reason; also when its read found it to be another kind of place).
    Shown(Place),
    /// The list's look changed (view, zoom, sort order, grouping, columns): its tab keeps it.
    LookChanged,
    /// Right click on the column header at this window position: show [`FileList::column_menu_entries`].
    ColumnMenu(Point<Pixels>),
    /// What a view tells the window, or the list in the same words: the item context menu (right click, the Menu
    /// key), a place to open in a new tab (middle click, Ctrl+Enter), opened files, a transfer or a throw into the
    /// trash a view asks for, Alt used for something in the list.
    View(ViewEvent),
    /// Something the user can undo happened (rename, new folder).
    Undo(UndoEntry),
    /// Opening this many files at once waits for confirmation: ask, then call
    /// [`FileList::open_selected_confirmed`].
    ConfirmOpen(usize),
    /// The shown server folder needs a login the user gives (a password, a host key to accept).
    NeedsLogin(RemotePath),
    /// The local copy of an opened server file was saved with changes: offer to upload it.
    RemoteEdited(crate::remote_files::RemoteCopy),
    /// A search should show its results in a new tab of this folder (setting "Search results in a new tab").
    SearchInNewTab { scope: Scope, query: String },
    /// A search started: the window runs it as a job of the operations panel (dropped unstarted, it ends at once).
    SearchStarted(crate::ops::SearchJob),
}

impl EventEmitter<ListEvent> for FileList {}
