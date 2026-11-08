//! The events a Rust plugin gets in [`crate::Plugin::event`].

use crate::abi::{self, FmEvent, FmStr};
use crate::{DialogId, OperationId, ProgressId};

/// Something happened that the plugin subscribed to ([`crate::Host::subscribe`]), or the answer to one of its
/// dialogs, file operations, progress cards or settings.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event<'a> {
    /// A list shows `folder` (a full path), the user refreshed it, or items in it changed on disk.
    Folder { folder: &'a str, reason: FolderReason },
    /// The selection of a list changed (once it rests): the selected items' full paths.
    Selection { window: &'a str, folder: &'a str, paths: Vec<&'a str> },
    /// Another tab became active.
    Tab { window: &'a str, tab: u64, folder: &'a str },
    /// filemar's theme changed ([`crate::Host::theme`]).
    Theme,
    /// filemar's language changed (a BCP 47 tag such as `"de"`).
    Language { language: &'a str },
    /// filemar started or is about to exit.
    App(AppEvent),
    /// A dialog was closed: the button (`None`: cancelled), the text of an input dialog, the choice of a choice
    /// dialog.
    Dialog { id: DialogId, button: Option<usize>, text: &'a str, choice: Option<usize> },
    /// A file operation ended.
    Operation { id: OperationId, result: OperationResult<'a> },
    /// The user cancelled a progress card.
    ProgressCancelled { id: ProgressId },
    /// The user changed one of the plugin's settings.
    Setting { id: &'a str, value: &'a str },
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
                    Event::Folder { folder: s(e.folder)?, reason }
                }
                abi::EVENT_SELECTION => Event::Selection {
                    window: s(e.window)?,
                    folder: s(e.folder)?,
                    paths: e.paths.as_slice().iter().filter_map(|&p| s(p)).collect(),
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
                },
                abi::EVENT_OPERATION => {
                    let result = match e.reason {
                        abi::RESULT_OK => OperationResult::Done,
                        abi::RESULT_CANCELLED => OperationResult::Cancelled,
                        _ => OperationResult::Failed(s(e.text)?),
                    };
                    Event::Operation { id: OperationId(e.id), result }
                }
                abi::EVENT_PROGRESS => Event::ProgressCancelled { id: ProgressId(e.id) },
                abi::EVENT_SETTING => Event::Setting { id: s(e.name)?, value: s(e.text)? },
                _ => return None,
            })
        }
    }
}
