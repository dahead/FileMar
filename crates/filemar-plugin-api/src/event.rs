//! The events a Rust plugin gets in [`crate::Plugin::event`].

use crate::abi::{self, FmEvent, FmStr};
use crate::{DialogId, OperationId, Pane, ProgressId};

/// Something happened that the plugin subscribed to ([`crate::Host::subscribe`]), or the answer to one of its
/// dialogs, file operations, progress cards or settings.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Event<'a> {
    /// A list shows `folder` (a full path), the user refreshed it, or items in it changed on disk. For
    /// [`FolderReason::Changed`] `names` are the names of the items that were created, changed or removed (a
    /// renamed item under both names, API 0.6); empty: not known, read the whole folder.
    Folder { folder: &'a str, reason: FolderReason, names: Vec<&'a str> },
    /// The selection or the focused item of a list changed (once it rests): how many items are selected and their
    /// full paths – none when more than [`crate::abi::EVENT_PATHS_MAX`] are selected (API 0.6; ask
    /// [`crate::Host::selection`] then). Sent for every list (API 0.5).
    Selection {
        window: &'a str,
        tab: u64,
        /// [`Pane::Tab`] or [`Pane::Second`].
        pane: Pane,
        folder: &'a str,
        count: usize,
        paths: Vec<&'a str>,
        focused: Option<&'a str>,
    },
    /// Another tab became active.
    Tab { window: &'a str, tab: u64, folder: &'a str },
    /// filemar's theme changed ([`crate::Host::theme`]).
    Theme,
    /// filemar's language changed (a BCP 47 tag such as `"de"`).
    Language { language: &'a str },
    /// filemar started or is about to exit.
    App(AppEvent),
    /// A dialog was closed: the button (`None`: cancelled), the text of an input dialog, the choice of a choice
    /// dialog, the values of a form (API 0.9; none when it was cancelled) as `(field id, value)` – read one with
    /// [`Event::value`].
    Dialog {
        id: DialogId,
        button: Option<usize>,
        text: &'a str,
        choice: Option<usize>,
        values: Vec<(&'a str, &'a str)>,
    },
    /// A file operation ended.
    Operation { id: OperationId, result: OperationResult<'a> },
    /// A file operation of the plugin made progress (API 0.5): `fraction` 0..=1 (`None`: unknown), bytes done and
    /// in all (0 when not counted), the current item.
    OperationProgress { id: OperationId, fraction: Option<f64>, done_bytes: u64, total_bytes: u64, item: &'a str },
    /// The user cancelled a progress card.
    ProgressCancelled { id: ProgressId },
    /// The user changed one of the plugin's settings.
    Setting { id: &'a str, value: &'a str },
    /// The user changed a live field of an open form (API 0.9, [`crate::FormField::live`]): answer with
    /// [`crate::Host::dialog_field_error`].
    DialogChanged { id: DialogId, field: &'a str, value: &'a str },
    /// filemar no longer waits for the answer of the job `job` (API 0.9): stop working on it; later answers are
    /// dropped.
    JobCancelled { job: u64 },
    /// The user paused the job `job` (API 0.9): stop working on it until [`Event::JobResumed`]. No job offers Pause
    /// yet.
    JobPaused { job: u64 },
    /// The user resumed the paused job `job` (API 0.9).
    JobResumed { job: u64 },
    /// No list shows or holds the children of the container `path` any more (API 0.9): it needs no
    /// [`crate::Host::nodes_changed`] and [`crate::Host::description_changed`] now.
    NodeReleased { path: &'a str },
}

/// Why a [`Event::Folder`] came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FolderReason {
    Shown,
    Refreshed,
    Changed,
}

/// [`Event::App`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppEvent {
    Started,
    Exiting,
}

/// How a file operation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationResult<'a> {
    Done,
    /// Some items failed: one "path: error" line each.
    Failed(&'a str),
    Cancelled,
}

impl<'a> Event<'a> {
    /// The value of the field `id` of a form's answer ([`Event::Dialog`]); `None` for other events and fields.
    pub fn value(&self, id: &str) -> Option<&'a str> {
        match self {
            Event::Dialog { values, .. } => values.iter().find(|(f, _)| *f == id).map(|&(_, v)| v),
            _ => None,
        }
    }

    /// # Safety
    /// `raw` must be null or point to a valid event whose strings and lists live for `'a`.
    pub(crate) unsafe fn from_raw(raw: *const FmEvent) -> Option<Event<'a>> {
        // SAFETY: the caller guarantees a valid pointer; `size` is read before anything else.
        unsafe {
            if raw.is_null() || (*raw).size < size_of::<FmEvent>() {
                return None;
            }
            let e = *raw;
            let s = |s: FmStr| s.as_str().ok();
            Some(match e.kind {
                abi::EVENT_FOLDER => {
                    let reason = match e.reason {
                        abi::FOLDER_SHOWN => FolderReason::Shown,
                        abi::FOLDER_REFRESHED => FolderReason::Refreshed,
                        _ => FolderReason::Changed,
                    };
                    let names = e.paths.as_slice().iter().filter_map(|&p| s(p)).collect();
                    Event::Folder { folder: s(e.folder)?, reason, names }
                }
                abi::EVENT_SELECTION => Event::Selection {
                    window: s(e.window)?,
                    tab: e.tab,
                    pane: Pane::from_raw(e.pane),
                    folder: s(e.folder)?,
                    count: usize::try_from(e.value).unwrap_or(0),
                    paths: e.paths.as_slice().iter().filter_map(|&p| s(p)).collect(),
                    focused: s(e.text).filter(|f| !f.is_empty()),
                },
                abi::EVENT_TAB => Event::Tab { window: s(e.window)?, tab: e.tab, folder: s(e.folder)? },
                abi::EVENT_THEME => Event::Theme,
                abi::EVENT_LANGUAGE => Event::Language { language: s(e.text)? },
                abi::EVENT_APP if e.reason == abi::APP_EXITING => Event::App(AppEvent::Exiting),
                abi::EVENT_APP => Event::App(AppEvent::Started),
                abi::EVENT_DIALOG => Event::Dialog {
                    id: DialogId(e.id),
                    button: usize::try_from(e.value).ok(),
                    text: s(e.text)?,
                    choice: usize::try_from(e.choice).ok(),
                    values: e
                        .fields
                        .as_slice()
                        .iter()
                        .zip(e.values.as_slice())
                        .filter_map(|(&f, &v)| Some((s(f)?, s(v)?)))
                        .collect(),
                },
                abi::EVENT_OPERATION => {
                    let result = match e.reason {
                        abi::RESULT_OK => OperationResult::Done,
                        abi::RESULT_CANCELLED => OperationResult::Cancelled,
                        _ => OperationResult::Failed(s(e.text)?),
                    };
                    Event::Operation { id: OperationId(e.id), result }
                }
                abi::EVENT_OPERATION_PROGRESS => Event::OperationProgress {
                    id: OperationId(e.id),
                    fraction: (e.fraction >= 0.0).then_some(e.fraction.min(1.0)),
                    done_bytes: e.done_bytes,
                    total_bytes: e.total_bytes,
                    item: s(e.text)?,
                },
                abi::EVENT_PROGRESS => Event::ProgressCancelled { id: ProgressId(e.id) },
                abi::EVENT_SETTING => Event::Setting { id: s(e.name)?, value: s(e.text)? },
                abi::EVENT_DIALOG_CHANGED => {
                    Event::DialogChanged { id: DialogId(e.id), field: s(e.name)?, value: s(e.text)? }
                }
                abi::EVENT_JOB_CANCELLED => Event::JobCancelled { job: e.id },
                abi::EVENT_JOB_PAUSED => Event::JobPaused { job: e.id },
                abi::EVENT_JOB_RESUMED => Event::JobResumed { job: e.id },
                abi::EVENT_NODE_RELEASED => Event::NodeReleased { path: s(e.folder)? },
                _ => return None,
            })
        }
    }
}
