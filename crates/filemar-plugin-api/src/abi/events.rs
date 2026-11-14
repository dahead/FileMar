//! Events: what a plugin subscribes to ([`super::FmHostApi::subscribe`]) and the answers to its dialogs, file
//! operations, progress cards and settings, all delivered through [`super::FmPluginApi::event`].

use super::{FmStr, FmStrList};

/// A list shows a folder, the user refreshed it, or the watcher saw it change (`reason`: `FOLDER_*`, `folder`;
/// with [`FOLDER_CHANGED`] `paths` holds the names of the items that changed, API 0.6).
pub const EVENT_FOLDER: u32 = 1 << 0;
/// The selection or the focused item of a list changed (`window`, `tab`, `pane`, `folder`, `value`: the number of
/// selected items, `paths`: their full paths, `text`: the focused item). Sent for every list (API 0.5; before only
/// for the active one) once its selection rests for a moment, not for every step of a drag. More than
/// [`EVENT_PATHS_MAX`] selected items come without `paths` (API 0.6): read them with `get_selection` when needed.
pub const EVENT_SELECTION: u32 = 1 << 1;
/// Another tab became active (`window`, `tab`, `folder`).
pub const EVENT_TAB: u32 = 1 << 2;
/// filemar's theme changed; read the colors with `get_theme`.
pub const EVENT_THEME: u32 = 1 << 3;
/// filemar's language changed (`text`: the new language tag). Texts the plugin registered are translated again.
pub const EVENT_LANGUAGE: u32 = 1 << 4;
/// filemar started or is about to exit (`reason`: `APP_*`).
pub const EVENT_APP: u32 = 1 << 5;
/// A file operation of the plugin made progress (API 0.5; `id`: the operation's, `fraction` 0..=1 or below 0
/// when unknown, `done_bytes` / `total_bytes`, `text`: the current item). At most 4 times per second per
/// operation; its end still comes as `EVENT_OPERATION`.
pub const EVENT_OPERATION_PROGRESS: u32 = 1 << 6;
/// All events a plugin can subscribe to.
pub const EVENT_ALL: u32 =
    EVENT_FOLDER | EVENT_SELECTION | EVENT_TAB | EVENT_THEME | EVENT_LANGUAGE | EVENT_APP | EVENT_OPERATION_PROGRESS;

/// The events a plugin built for minor version `minor` of [`super::API_MAJOR`] can subscribe to, so an event added
/// later never reaches it. Every event of [`EVENT_ALL`] existed in [`super::API_MINOR_MIN`]; a new one is left out
/// here for the minors before it.
pub const fn events_of(minor: u16) -> u32 {
    let _ = minor;
    EVENT_ALL
}

/// A dialog was closed (`id`: the dialog's, `value`: the button index or -1 when it was cancelled – Esc, the close
/// button or the cancel button, see `FmDialog` –, `text`: the input of a text dialog, `choice`: the chosen entry of
/// a choice dialog or -1; a form's values in `fields` and `values`, API 0.9, none when it was cancelled). Always
/// delivered.
pub const EVENT_DIALOG: u32 = 1 << 16;
/// A file operation ended (`id`: the operation's, `reason`: `RESULT_*`, `text`: the errors, one per line).
/// Always delivered.
pub const EVENT_OPERATION: u32 = 1 << 17;
/// The user cancelled a progress card (`id`: the progress's). Always delivered.
pub const EVENT_PROGRESS: u32 = 1 << 18;
/// The user changed one of the plugin's settings (`name`: its id, `text`: the new value). Always delivered.
pub const EVENT_SETTING: u32 = 1 << 19;
/// The user changed a `FIELD_LIVE` field of an open form (API 0.9; `id`: the dialog's, `name`: the field's id,
/// `text`: its value), after a pause in typing; a check box or a drop-down at once. Always delivered.
pub const EVENT_DIALOG_CHANGED: u32 = 1 << 20;
/// filemar no longer waits for the answer of a job (API 0.9; `id`: the job): the plugin may stop working on it;
/// later answers are dropped. Always delivered.
pub const EVENT_JOB_CANCELLED: u32 = 1 << 21;
/// No list shows or caches a level of the plugin's virtual file systems any more (API 0.9; `folder`: its path), so
/// it no longer needs [`super::FmHostApi::entries_changed`] and [`super::FmHostApi::level_changed`]. Always
/// delivered.
pub const EVENT_FOLDER_RELEASED: u32 = 1 << 22;
/// The user paused a job whose card offers Pause (API 0.9; `id`: the job): the plugin stops working on it until
/// [`EVENT_JOB_RESUMED`] and keeps what it did. Always delivered. No job of this version offers Pause yet.
pub const EVENT_JOB_PAUSED: u32 = 1 << 23;
/// The user resumed a paused job (API 0.9; `id`: the job). Always delivered.
pub const EVENT_JOB_RESUMED: u32 = 1 << 24;

/// [`FmEvent::reason`] of [`EVENT_FOLDER`]: a list started showing the folder.
pub const FOLDER_SHOWN: u32 = 1;
/// The user refreshed the folder (F5).
pub const FOLDER_REFRESHED: u32 = 2;
/// The folder watcher saw items of the folder change (a folder that keeps changing: at most every 2 s). `paths`
/// holds the names (not paths) of the items that were created, changed or removed – a renamed item under its old
/// and its new name –, each once (API 0.6). It is empty when they are not known or more than [`EVENT_PATHS_MAX`]
/// changed: then read the whole folder.
pub const FOLDER_CHANGED: u32 = 3;

/// Most entries of [`FmEvent::paths`] in [`EVENT_FOLDER`] and [`EVENT_SELECTION`] (API 0.6).
pub const EVENT_PATHS_MAX: usize = 10_000;

/// [`FmEvent::reason`] of [`EVENT_APP`]: filemar's first window is open (sent to a plugin once, right after it
/// subscribed when filemar is already running).
pub const APP_STARTED: u32 = 1;
/// filemar is about to exit; the plugin is shut down right after.
pub const APP_EXITING: u32 = 2;

/// [`FmEvent::reason`] of [`EVENT_OPERATION`]: everything was done.
pub const RESULT_OK: u32 = 0;
/// Some items failed (`text` lists them).
pub const RESULT_FAILED: u32 = 1;
/// The user cancelled it (or a conflict).
pub const RESULT_CANCELLED: u32 = 2;

/// Something happened. Which fields are set depends on `kind` (see the `EVENT_*` constants); the others are
/// empty / zero.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmEvent {
    pub size: usize,
    /// One `EVENT_*` flag.
    pub kind: u32,
    pub reason: u32,
    /// Full path of a folder. Virtual folders, archives and search results send no folder events.
    pub folder: FmStr,
    /// Id of the window (as in [`super::FmWindowInfo::id`]).
    pub window: FmStr,
    /// Id of a tab (as in [`super::FmTabInfo::id`]).
    pub tab: u64,
    /// Id of the dialog, operation or progress this answers.
    pub id: u64,
    /// The button of a dialog (-1: cancelled); the number of selected items (API 0.6).
    pub value: i64,
    /// The chosen entry of a choice dialog (-1: none).
    pub choice: i64,
    pub text: FmStr,
    /// The id of a setting.
    pub name: FmStr,
    /// Full paths (the selection) or names (the items of a folder that changed, API 0.6).
    pub paths: FmStrList,
    /// `PANE_TAB` or `PANE_SECOND`: which list of the tab (API 0.5).
    pub pane: u32,
    /// Progress 0..=1; below 0: unknown (API 0.5).
    pub fraction: f64,
    /// Bytes done and in all (API 0.5; 0 when the operation does not count bytes).
    pub done_bytes: u64,
    pub total_bytes: u64,
    /// The answer of a form ([`super::DIALOG_FORM`], API 0.9): the ids of its fields that have a value, and their
    /// values (`values[i]` belongs to `fields[i]`).
    pub fields: FmStrList,
    pub values: FmStrList,
}
