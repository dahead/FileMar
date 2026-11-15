//! The events a Rust plugin gets in [`crate::Plugin::event`].

use crate::abi::{self, FmEvent, FmStr, FmStrList, Growable, read_struct};
use crate::canvas::Point;
use crate::canvas_event::{Buttons, Modifiers, PointerButton};
use crate::{DialogId, OperationId, Pane, ProgressId};
use std::ffi::c_void;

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
    /// A dialog was closed: the button (`None`: cancelled) and, from a [`crate::Form`] (API 0.9), the values of
    /// its controls as `(control id, value)` – none when it was cancelled; read one with [`Event::value`]. From a
    /// [`crate::Dialog`] of API 0.8: the text of an input dialog and the choice of a choice dialog.
    Dialog {
        id: DialogId,
        button: Option<usize>,
        text: &'a str,
        choice: Option<usize>,
        values: Vec<(&'a str, &'a str)>,
    },
    /// A file operation started with [`crate::Host::file_operation`] ended, for a plugin whose manifest says
    /// API 0.8; from 0.9 on [`Event::JobEnded`] comes.
    Operation { id: OperationId, result: OperationResult<'a> },
    /// A file operation of the plugin made progress (API 0.5): `fraction` 0..=1 (`None`: unknown), bytes done and
    /// in all (0 when not counted), the current item.
    OperationProgress { id: OperationId, fraction: Option<f64>, done_bytes: u64, total_bytes: u64, item: &'a str },
    /// The user cancelled a progress card, for a plugin whose manifest says API 0.8; from 0.9 on
    /// [`Event::JobCancelled`] comes.
    ProgressCancelled { id: ProgressId },
    /// The user changed one of the plugin's settings.
    Setting { id: &'a str, value: &'a str },
    /// The user changed a live control of an open dialog (API 0.9, [`crate::Control::live`]): answer with
    /// [`crate::Host::dialog_field_error`].
    DialogChanged { id: DialogId, field: &'a str, value: &'a str },
    /// The job `job` was cancelled (API 0.9): filemar no longer waits for the answer of a request – later answers
    /// are dropped –, or the user cancelled work the plugin started ([`crate::Host::job_start`]). Stop working on
    /// it.
    JobCancelled { job: u64 },
    /// A file operation the plugin asked for ([`crate::Host::operation`]) made progress (API 0.9): `fraction`
    /// 0..=1 (`None`: unknown), bytes done and in all (0 when not counted), the current item.
    JobProgress { job: u64, fraction: Option<f64>, done: u64, total: u64, item: &'a str },
    /// A file operation the plugin asked for ended (API 0.9): `errors` holds one `"<path>: <error>"` per item
    /// that failed.
    JobEnded { job: u64, result: JobResult, errors: Vec<&'a str> },
    /// The user paused the job `job` (API 0.9): stop working on it until [`Event::JobResumed`]. No job offers Pause
    /// yet.
    JobPaused { job: u64 },
    /// The user resumed the paused job `job` (API 0.9).
    JobResumed { job: u64 },
    /// No list shows or holds the children of the container `path` any more (API 0.9): it needs no
    /// [`crate::Host::nodes_changed`] and [`crate::Host::description_changed`] now.
    NodeReleased { path: &'a str },
    /// A surface of the plugin starts showing in the window `window`, next to the list that shows `folder`; sent
    /// again when that list shows another folder (API 0.9).
    SurfaceShown { surface: &'a str, window: &'a str, folder: &'a str },
    /// No window shows the surface any more (API 0.9).
    SurfaceHidden { surface: &'a str },
    /// The user changed the control `control` of a widget surface in `window` (API 0.9): answer with
    /// [`crate::Host::surface_set_error`] where it is wrong.
    SurfaceChanged { surface: &'a str, window: &'a str, control: &'a str, value: &'a str },
    /// The user pressed the button `button` of a widget surface in `window` (API 0.9), with the values of the
    /// surface's controls as `(control id, value)`; read one with [`Event::value`].
    SurfaceButton { surface: &'a str, window: &'a str, button: &'a str, values: Vec<(&'a str, &'a str)> },
    /// The selection of a node surface changed (API 0.9): the paths of the selected nodes and the focused one; of
    /// a canvas the targets of its selected items and the one clicked last.
    SurfaceSelection { surface: &'a str, window: &'a str, paths: Vec<&'a str>, focused: Option<&'a str> },
    /// A mouse button went down over a canvas (API 0.9) at `at` (the canvas's logical pixels, before any
    /// transform), over the topmost item with the hit id `hit` (0: none); `clicks` 2 for a double click.
    CanvasPointerDown {
        surface: &'a str,
        window: &'a str,
        at: Point,
        button: PointerButton,
        clicks: u32,
        modifiers: Modifiers,
        hit: u64,
    },
    /// A mouse button went up after it went down over a canvas (API 0.9).
    CanvasPointerUp {
        surface: &'a str,
        window: &'a str,
        at: Point,
        button: PointerButton,
        modifiers: Modifiers,
        hit: u64,
    },
    /// The pointer moved over a canvas (API 0.9): while a button is held, and with
    /// [`crate::CanvasSurface::hover`] while none is.
    CanvasPointerMove { surface: &'a str, window: &'a str, at: Point, buttons: Buttons, modifiers: Modifiers, hit: u64 },
    /// The wheel or the touchpad scrolled over a canvas (API 0.9), by `dx` / `dy` logical pixels (a positive `dy`
    /// scrolls the content down).
    CanvasWheel { surface: &'a str, window: &'a str, at: Point, dx: f32, dy: f32, modifiers: Modifiers, hit: u64 },
    /// A key went down while a canvas has the keyboard and filemar has no shortcut for it (API 0.9): its name as
    /// filemar's shortcuts write it (`"a"`, `"enter"`, `"left"`) and the text it types (may be empty).
    CanvasKeyDown { surface: &'a str, window: &'a str, key: &'a str, text: &'a str, modifiers: Modifiers, repeat: bool },
    /// A key went up while a canvas has the keyboard (API 0.9).
    CanvasKeyUp { surface: &'a str, window: &'a str, key: &'a str, modifiers: Modifiers },
    /// A canvas's size in logical pixels and its scale (physical pixels per logical pixel) in a window (API 0.9).
    CanvasSize { surface: &'a str, window: &'a str, width: f32, height: f32, scale: f32 },
    /// A canvas got or lost the keyboard (API 0.9).
    CanvasFocus { surface: &'a str, window: &'a str, focused: bool },
    /// A canvas started or stopped showing in a window (API 0.9): stop animating where it shows nowhere.
    CanvasVisibility { surface: &'a str, window: &'a str, visible: bool },
    /// Whether a canvas should show changes at once instead of animating them (API 0.9).
    CanvasMotion { surface: &'a str, window: &'a str, reduced: bool },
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

/// How a job ended that the plugin asked filemar for ([`Event::JobEnded`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobResult {
    Done,
    /// Some items failed.
    Failed,
    Cancelled,
}

/// Reads the struct of an event, `None` when it is too small.
///
/// # Safety
/// `raw` must be null or point to a struct that starts with its size, as large as that says.
unsafe fn of<T: Growable>(raw: *const c_void) -> Option<T> {
    // SAFETY: forwarded.
    unsafe { read_struct(raw.cast::<T>()) }
}

/// # Safety
/// The list's strings must live for `'a`.
unsafe fn strs<'a>(list: FmStrList) -> Vec<&'a str> {
    // SAFETY: forwarded.
    unsafe { list.as_slice().iter().filter_map(|&s| s.as_str().ok()).collect() }
}

/// A surface's event of API 0.9 ([`crate::abi::surface`]); `None` for a kind that is none.
///
/// # Safety
/// As [`Event::from_kind`].
unsafe fn surface_event<'a>(kind: u32, raw: *const c_void) -> Option<Event<'a>> {
    // SAFETY: forwarded; every string is borrowed for `'a`.
    unsafe {
        let s = |s: FmStr| s.as_str().ok();
        Some(match kind {
            abi::EVENT_SURFACE_SHOWN => {
                let e = of::<abi::FmSurfaceShownEvent>(raw)?;
                Event::SurfaceShown { surface: s(e.surface)?, window: s(e.window)?, folder: s(e.folder)? }
            }
            abi::EVENT_SURFACE_HIDDEN => {
                Event::SurfaceHidden { surface: s(of::<abi::FmSurfaceHiddenEvent>(raw)?.surface)? }
            }
            abi::EVENT_SURFACE_CHANGED => {
                let e = of::<abi::FmSurfaceChangedEvent>(raw)?;
                let (surface, window) = (s(e.surface)?, s(e.window)?);
                Event::SurfaceChanged { surface, window, control: s(e.control)?, value: s(e.value)? }
            }
            abi::EVENT_SURFACE_BUTTON => {
                let e = of::<abi::FmSurfaceButtonEvent>(raw)?;
                let values = e.ids.as_slice().iter().zip(e.values.as_slice());
                Event::SurfaceButton {
                    surface: s(e.surface)?,
                    window: s(e.window)?,
                    button: s(e.button)?,
                    values: values.filter_map(|(&c, &v)| Some((s(c)?, s(v)?))).collect(),
                }
            }
            abi::EVENT_SURFACE_SELECTION => {
                let e = of::<abi::FmSurfaceSelectionEvent>(raw)?;
                Event::SurfaceSelection {
                    surface: s(e.surface)?,
                    window: s(e.window)?,
                    paths: strs(e.paths),
                    focused: s(e.focused).filter(|f| !f.is_empty()),
                }
            }
            _ => return None,
        })
    }
}

impl<'a> Event<'a> {
    /// An event of API 0.9: `kind` and the struct of that kind; `None` for a kind this SDK does not know.
    ///
    /// # Safety
    /// `raw` must be null or point to the valid struct of `kind`, whose strings and lists live for `'a`.
    pub(crate) unsafe fn from_kind(kind: u32, raw: *const c_void) -> Option<Event<'a>> {
        // SAFETY: the caller guarantees the struct of the kind; every string is borrowed for `'a`.
        unsafe {
            let s = |s: FmStr| s.as_str().ok();
            Some(match kind {
                abi::EVENT_FOLDER => {
                    let e = of::<abi::FmFolderEvent>(raw)?;
                    let reason = match e.reason {
                        abi::FOLDER_SHOWN => FolderReason::Shown,
                        abi::FOLDER_REFRESHED => FolderReason::Refreshed,
                        _ => FolderReason::Changed,
                    };
                    Event::Folder { folder: s(e.folder)?, reason, names: strs(e.names) }
                }
                abi::EVENT_SELECTION => {
                    let e = of::<abi::FmSelectionEvent>(raw)?;
                    Event::Selection {
                        window: s(e.window)?,
                        tab: e.tab,
                        pane: Pane::from_raw(e.pane),
                        folder: s(e.folder)?,
                        count: usize::try_from(e.count).unwrap_or(usize::MAX),
                        paths: strs(e.paths),
                        focused: s(e.focused).filter(|f| !f.is_empty()),
                    }
                }
                abi::EVENT_TAB => {
                    let e = of::<abi::FmTabEvent>(raw)?;
                    Event::Tab { window: s(e.window)?, tab: e.tab, folder: s(e.folder)? }
                }
                abi::EVENT_THEME => Event::Theme,
                abi::EVENT_LANGUAGE => Event::Language { language: s(of::<abi::FmLanguageEvent>(raw)?.language)? },
                abi::EVENT_APP => Event::App(match of::<abi::FmAppEvent>(raw)?.reason {
                    abi::APP_EXITING => AppEvent::Exiting,
                    _ => AppEvent::Started,
                }),
                abi::EVENT_DIALOG => {
                    let e = of::<abi::FmDialogEvent>(raw)?;
                    let values = e.ids.as_slice().iter().zip(e.values.as_slice());
                    Event::Dialog {
                        id: DialogId(e.dialog),
                        button: usize::try_from(e.button).ok(),
                        text: "",
                        choice: None,
                        values: values.filter_map(|(&f, &v)| Some((s(f)?, s(v)?))).collect(),
                    }
                }
                abi::EVENT_DIALOG_CHANGED => {
                    let e = of::<abi::FmDialogChangedEvent>(raw)?;
                    Event::DialogChanged { id: DialogId(e.dialog), field: s(e.control)?, value: s(e.value)? }
                }
                abi::EVENT_SETTING => {
                    let e = of::<abi::FmSettingEvent>(raw)?;
                    Event::Setting { id: s(e.id)?, value: s(e.value)? }
                }
                abi::EVENT_JOB_CANCELLED => Event::JobCancelled { job: of::<abi::FmJobEvent>(raw)?.job },
                abi::EVENT_JOB_PAUSED => Event::JobPaused { job: of::<abi::FmJobEvent>(raw)?.job },
                abi::EVENT_JOB_RESUMED => Event::JobResumed { job: of::<abi::FmJobEvent>(raw)?.job },
                abi::EVENT_JOB_PROGRESS => {
                    let e = of::<abi::FmJobProgressEvent>(raw)?;
                    Event::JobProgress {
                        job: e.job,
                        fraction: (e.fraction >= 0.0).then_some(e.fraction.min(1.0)),
                        done: e.done,
                        total: e.total,
                        item: s(e.item)?,
                    }
                }
                abi::EVENT_JOB_ENDED => {
                    let e = of::<abi::FmJobEndedEvent>(raw)?;
                    let result = match e.result {
                        abi::RESULT_OK => JobResult::Done,
                        abi::RESULT_CANCELLED => JobResult::Cancelled,
                        _ => JobResult::Failed,
                    };
                    Event::JobEnded { job: e.job, result, errors: strs(e.errors) }
                }
                abi::EVENT_NODE_RELEASED => Event::NodeReleased { path: s(of::<abi::FmNodeReleasedEvent>(raw)?.path)? },
                abi::EVENT_SURFACE_SHOWN..=abi::EVENT_SURFACE_SELECTION => return surface_event(kind, raw),
                _ => return crate::canvas_event::read(kind, raw),
            })
        }
    }

    /// The value of the control `id` of a dialog's answer ([`Event::Dialog`]) or a surface's button
    /// ([`Event::SurfaceButton`]); `None` for other events and controls.
    pub fn value(&self, id: &str) -> Option<&'a str> {
        match self {
            Event::Dialog { values, .. } | Event::SurfaceButton { values, .. } => {
                values.iter().find(|(f, _)| *f == id).map(|&(_, v)| v)
            }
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
                    values: Vec::new(),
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
