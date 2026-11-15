//! Events: what a plugin subscribes to ([`super::FmHostApi::subscribe`]) and what always reaches it (the answers
//! to its dialogs, the changes of its settings, what happens to its jobs).
//!
//! A plugin of API 0.9 gets each event as a struct of its own through [`super::FmPluginApi::on_event`], with the
//! event's `EVENT_*` flag as its kind:
//!
//! | Kind | Struct |
//! |---|---|
//! | [`EVENT_FOLDER`] | [`FmFolderEvent`] |
//! | [`EVENT_SELECTION`] | [`FmSelectionEvent`] |
//! | [`EVENT_TAB`] | [`FmTabEvent`] |
//! | [`EVENT_THEME`] | [`super::FmTheme`], the new colors |
//! | [`EVENT_LANGUAGE`] | [`FmLanguageEvent`] |
//! | [`EVENT_APP`] | [`FmAppEvent`] |
//! | [`EVENT_JOB_PROGRESS`] | [`FmJobProgressEvent`] |
//! | [`EVENT_DIALOG`] | [`FmDialogEvent`] |
//! | [`EVENT_DIALOG_CHANGED`] | [`FmDialogChangedEvent`] |
//! | [`EVENT_SETTING`] | [`FmSettingEvent`] |
//! | [`EVENT_JOB_CANCELLED`], [`EVENT_JOB_PAUSED`], [`EVENT_JOB_RESUMED`] | [`FmJobEvent`] |
//! | [`EVENT_JOB_ENDED`] | [`FmJobEndedEvent`] |
//! | [`EVENT_NODE_RELEASED`] | [`FmNodeReleasedEvent`] |
//! | [`EVENT_SURFACE_SHOWN`] | [`super::FmSurfaceShownEvent`] |
//! | [`EVENT_SURFACE_HIDDEN`] | [`super::FmSurfaceHiddenEvent`] |
//! | [`EVENT_SURFACE_CHANGED`] | [`super::FmSurfaceChangedEvent`] |
//! | [`EVENT_SURFACE_BUTTON`] | [`super::FmSurfaceButtonEvent`] |
//! | [`EVENT_SURFACE_SELECTION`] | [`super::FmSurfaceSelectionEvent`] |
//!
//! The events of canvas surfaces have kinds of their own that are no flags ([`super::canvas_events`]).
//!
//! A plugin built for API 0.8 gets every event as one [`FmEvent`] through [`super::FmPluginApi::event`], and
//! [`EVENT_OPERATION`], [`EVENT_OPERATION_PROGRESS`] and [`EVENT_PROGRESS`] instead of the job events.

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
/// A job the plugin asked filemar for – a file operation ([`super::ops`]) – made progress (API 0.9,
/// [`FmJobProgressEvent`]). At most 4 times per second per job; its end comes as [`EVENT_JOB_ENDED`].
pub const EVENT_JOB_PROGRESS: u32 = 1 << 7;
/// All events a plugin of API 0.8 can subscribe to.
pub const EVENT_ALL: u32 =
    EVENT_FOLDER | EVENT_SELECTION | EVENT_TAB | EVENT_THEME | EVENT_LANGUAGE | EVENT_APP | EVENT_OPERATION_PROGRESS;
/// Every event that needs a subscription, in any API version; all others always reach the plugin.
pub const EVENT_SUBSCRIBED: u32 = EVENT_ALL | EVENT_JOB_PROGRESS;

/// The events a plugin built for minor version `minor` of [`super::API_MAJOR`] can subscribe to, so an event added
/// later never reaches it: from API 0.9 on [`EVENT_JOB_PROGRESS`] takes the place of [`EVENT_OPERATION_PROGRESS`].
pub const fn events_of(minor: u16) -> u32 {
    if minor >= 9 { EVENT_ALL & !EVENT_OPERATION_PROGRESS | EVENT_JOB_PROGRESS } else { EVENT_ALL }
}

/// A dialog was closed (`id`: the dialog's, `value`: the button index or -1 when it was cancelled – Esc, the close
/// button or the cancel button, see `FmDialog` –, `text`: the input of a text dialog, `choice`: the chosen entry of
/// a choice dialog or -1). Always delivered.
pub const EVENT_DIALOG: u32 = 1 << 16;
/// A file operation ended (`id`: the operation's, `reason`: `RESULT_*`, `text`: the errors, one per line).
/// Always delivered.
pub const EVENT_OPERATION: u32 = 1 << 17;
/// The user cancelled a progress card (`id`: the progress's). Always delivered.
pub const EVENT_PROGRESS: u32 = 1 << 18;
/// The user changed one of the plugin's settings (`name`: its id, `text`: the new value). Always delivered.
pub const EVENT_SETTING: u32 = 1 << 19;
/// The user changed a live control of an open dialog (API 0.9, [`FmDialogChangedEvent`]), after a pause in
/// typing; a check box or a drop-down at once. Always delivered.
pub const EVENT_DIALOG_CHANGED: u32 = 1 << 20;
/// filemar no longer waits for the answer of a job (API 0.9; `id`: the job): the plugin may stop working on it;
/// later answers are dropped. Always delivered.
pub const EVENT_JOB_CANCELLED: u32 = 1 << 21;
/// No list shows or holds the children of a container of the plugin any more (API 0.9; `folder`: its path), so it
/// no longer needs [`super::FmHostApi::nodes_changed`] and [`super::FmHostApi::description_changed`]. Always
/// delivered.
pub const EVENT_NODE_RELEASED: u32 = 1 << 22;
/// The user paused a job whose card offers Pause (API 0.9; `id`: the job): the plugin stops working on it until
/// [`EVENT_JOB_RESUMED`] and keeps what it did. Always delivered. No job of this version offers Pause yet.
pub const EVENT_JOB_PAUSED: u32 = 1 << 23;
/// The user resumed a paused job (API 0.9; `id`: the job). Always delivered.
pub const EVENT_JOB_RESUMED: u32 = 1 << 24;
/// A job the plugin asked filemar for – a file operation ([`super::ops`]) – ended (API 0.9, [`FmJobEndedEvent`]).
/// Always delivered.
pub const EVENT_JOB_ENDED: u32 = 1 << 25;
/// A surface of the plugin ([`super::surface`]) starts showing in a window, or the list it accompanies there shows
/// another folder (API 0.9, [`super::FmSurfaceShownEvent`]). Always delivered.
pub const EVENT_SURFACE_SHOWN: u32 = 1 << 26;
/// No window shows a surface of the plugin any more (API 0.9, [`super::FmSurfaceHiddenEvent`]). Always delivered.
pub const EVENT_SURFACE_HIDDEN: u32 = 1 << 27;
/// The user changed a control of a widget surface (API 0.9, [`super::FmSurfaceChangedEvent`]), after a pause in
/// typing; a check box or a drop-down at once. Always delivered.
pub const EVENT_SURFACE_CHANGED: u32 = 1 << 28;
/// The user pressed a button of a widget surface (API 0.9, [`super::FmSurfaceButtonEvent`]). Always delivered.
pub const EVENT_SURFACE_BUTTON: u32 = 1 << 29;
/// The selection of a node surface changed (API 0.9, [`super::FmSurfaceSelectionEvent`]), once it rests. Always
/// delivered.
pub const EVENT_SURFACE_SELECTION: u32 = 1 << 30;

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

/// Something happened, for a plugin built for API 0.8. Which fields are set depends on `kind` (see the `EVENT_*`
/// constants); the others are empty / zero.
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
}

/// [`EVENT_FOLDER`] (API 0.9): a list shows a folder, the user refreshed it, or the watcher saw it change.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmFolderEvent {
    pub size: usize,
    /// Full path of the folder. Nodes, archives and search results send no folder events.
    pub folder: FmStr,
    /// `FOLDER_*`.
    pub reason: u32,
    /// [`FOLDER_CHANGED`]: the names of the items that changed; empty: not known, read the whole folder.
    pub names: FmStrList,
}

/// [`EVENT_SELECTION`] (API 0.9): the selection or the focused item of a list changed. Sent for every list once
/// its selection rests for a moment.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSelectionEvent {
    pub size: usize,
    /// Id of the list's window.
    pub window: FmStr,
    /// Id of the list's tab; for the second list its window's active tab.
    pub tab: u64,
    /// `PANE_TAB` or `PANE_SECOND`.
    pub pane: u32,
    /// What the list shows: a folder's path, or the path of a container of nodes.
    pub folder: FmStr,
    /// The number of selected items.
    pub count: u64,
    /// Their full paths (of nodes: their paths); empty when more than [`EVENT_PATHS_MAX`] are selected: read them
    /// with `get_selection` when needed.
    pub paths: FmStrList,
    /// The focused item's path; empty: none.
    pub focused: FmStr,
}

/// [`EVENT_TAB`] (API 0.9): another tab became its window's active tab.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmTabEvent {
    pub size: usize,
    pub window: FmStr,
    pub tab: u64,
    /// What the tab shows; empty for a terminal tab.
    pub folder: FmStr,
}

/// [`EVENT_LANGUAGE`] (API 0.9): filemar's language changed. Texts the plugin registered are translated again.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmLanguageEvent {
    pub size: usize,
    /// The new language as a BCP 47 tag.
    pub language: FmStr,
}

/// [`EVENT_APP`] (API 0.9): filemar started or is about to exit.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmAppEvent {
    pub size: usize,
    /// `APP_*`.
    pub reason: u32,
}

/// [`EVENT_DIALOG`] (API 0.9): a dialog of the plugin ([`super::FmForm`]) was answered.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDialogEvent {
    pub size: usize,
    /// The dialog's id.
    pub dialog: u64,
    /// The index of the button; -1: cancelled (Esc, the close button or the cancel button).
    pub button: i64,
    /// The ids of the dialog's controls that have a value, and their values (`values[i]` belongs to `ids[i]`);
    /// none when it was cancelled.
    pub ids: FmStrList,
    pub values: FmStrList,
}

/// [`EVENT_DIALOG_CHANGED`] (API 0.9): the user changed a live control of an open dialog.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDialogChangedEvent {
    pub size: usize,
    pub dialog: u64,
    /// The control's id.
    pub control: FmStr,
    pub value: FmStr,
}

/// [`EVENT_SETTING`] (API 0.9): the user changed one of the plugin's settings.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSettingEvent {
    pub size: usize,
    /// The setting's id.
    pub id: FmStr,
    /// Its new value.
    pub value: FmStr,
}

/// [`EVENT_JOB_CANCELLED`], [`EVENT_JOB_PAUSED`] and [`EVENT_JOB_RESUMED`] (API 0.9): what the user or filemar
/// did with a job – a request of filemar, or work the plugin started ([`super::FmHostApi::job_start`]).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmJobEvent {
    pub size: usize,
    pub job: u64,
}

/// [`EVENT_JOB_PROGRESS`] (API 0.9): how far a job is that the plugin asked filemar for.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmJobProgressEvent {
    pub size: usize,
    pub job: u64,
    /// 0..=1; below 0: unknown.
    pub fraction: f64,
    /// Bytes done and in all (0: the job does not count bytes).
    pub done: u64,
    pub total: u64,
    /// The item it works on; may be empty.
    pub item: FmStr,
}

/// [`EVENT_JOB_ENDED`] (API 0.9): a job the plugin asked filemar for ended.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmJobEndedEvent {
    pub size: usize,
    pub job: u64,
    /// `RESULT_*`.
    pub result: u32,
    /// [`RESULT_FAILED`]: one text per item that failed (`"<path>: <error>"`).
    pub errors: FmStrList,
}

/// [`EVENT_NODE_RELEASED`] (API 0.9): no list shows or holds the children of a container of the plugin any more.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNodeReleasedEvent {
    pub size: usize,
    /// The container's path.
    pub path: FmStr,
}
