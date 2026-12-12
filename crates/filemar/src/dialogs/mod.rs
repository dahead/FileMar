//! Modal dialogs of a window: properties, batch rename, disk usage, open with, tab sessions, group name and the
//! confirmation questions, select by pattern, connect to server, disconnect, saved searches and scan folder. Each dialog is an
//! entity the window shows over a dimmed backdrop
//! (`widgets::modal::overlay`, hosted by the window's dialog part); it handles Esc (cancel) and Enter (default button,
//! unless a push button has the focus: Enter clicks that one) itself and reports its answer as an event. Tab moves
//! through its text fields and controls and never leaves it (`widgets::focus`, set up by the overlay).
//! Background work (sizes, hashes, scans) runs on worker threads that send messages to a foreground task
//! ([`pump`]); no dialog does I/O on the UI thread.

mod base;
pub(crate) mod batch_rename;
pub(crate) mod confirm;
pub(crate) mod connect_server;
pub(crate) mod disconnect;
pub(crate) mod disk_usage;
pub(crate) mod open_with;
pub(crate) mod pattern_select;
pub(crate) mod properties;
pub(crate) mod saved_search;
pub(crate) mod scan_folder;
pub(crate) mod sync_pair;
pub(crate) mod tab_sessions;
pub(crate) mod tag_edit;
mod treemap;

pub(crate) use base::{DialogEvent, pump};

/// Whether a dialog makes something new or edits what exists (its title and its Save button say which).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DialogMode {
    New,
    Edit,
}
pub(crate) use properties::Properties;
