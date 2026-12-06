//! One item's page of the properties dialog: what its worker read, the permission changes and the hash.

use super::hash::{Hash, HashRun, PageHash};
use super::mode::{Answered, ModeChange, ModeError};
use super::msg::PageMsg;
use crate::widgets::TextInput;
use filemar_core::tags::ItemTags;
use filemar_fs::control::Control;
use filemar_fs::listing::{Right, UnixMode, Who};
use filemar_fs::usage::FolderSize;
use filemar_platform::{DiskSpace, FileDetails};
use gpui::{Entity, Subscription};
use std::path::PathBuf;

/// What the page's worker read about the item.
#[derive(Default)]
pub(super) struct PageFacts {
    pub(super) type_name: Option<String>,
    pub(super) details: Option<FileDetails>,
    pub(super) link_target: Option<PathBuf>,
    /// Running (`false`) or final size of a folder's contents.
    pub(super) contents: Option<(FolderSize, bool)>,
    /// A drive's capacity and free space (drives are not counted file by file).
    pub(super) space: Option<DiskSpace>,
    /// The item's tags (`None`: none, or not read yet).
    pub(super) tags: Option<ItemTags>,
}

pub(super) struct Page {
    /// Index into the dialog's items.
    index: usize,
    facts: PageFacts,
    mode_error: Option<ModeError>,
    /// Permission changes on their way to the item.
    mode_change: ModeChange,
    hash: PageHash,
    /// The field to compare a finished hash with.
    compare: Option<(Entity<TextInput>, Subscription)>,
    /// Cancels the page's workers when another page is shown.
    control: Control,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl Page {
    /// The page of item `index`, whose workers stop on `control`.
    pub(super) fn new(index: usize, control: Control) -> Self {
        Page {
            index,
            facts: PageFacts::default(),
            mode_error: None,
            mode_change: ModeChange::default(),
            hash: PageHash::new(),
            compare: None,
            control,
        }
    }

    pub(super) fn index(&self) -> usize {
        self.index
    }

    pub(super) fn facts(&self) -> &PageFacts {
        &self.facts
    }

    /// Why the last permission change failed.
    pub(super) fn mode_error(&self) -> Option<&ModeError> {
        self.mode_error.as_ref()
    }

    pub(super) fn hash(&self) -> &Hash {
        self.hash.state()
    }

    /// Takes the worker's news (not the answer of a permission change); false when nothing changed (an older hash
    /// run's message).
    pub(super) fn apply(&mut self, msg: PageMsg) -> bool {
        let facts = &mut self.facts;
        match msg {
            PageMsg::Contents(size, done) => facts.contents = Some((size, done)),
            PageMsg::HashProgress { run, read } => return self.hash.progress(run, read),
            PageMsg::Hash { run, result } => return self.hash.finish(run, result),
            PageMsg::Details(details) => {
                self.mode_change.read(details.mode);
                facts.details = Some(details);
            }
            PageMsg::LinkTarget(target) => facts.link_target = Some(target),
            PageMsg::TypeName(name) => facts.type_name = Some(name),
            PageMsg::Space(space) => facts.space = Some(space),
            PageMsg::Tags(value) => facts.tags = Some(value),
            PageMsg::Mode(_) => return false,
        }
        true
    }

    /// The item's permission bits are known (they can be changed).
    pub(super) fn has_mode(&self) -> bool {
        self.facts.details.as_ref().is_some_and(|d| d.mode.is_some())
    }

    /// Flips `right` of `who` in the shown bits; the bits to send now, or `None` while a change is on its way (they
    /// follow its answer).
    pub(super) fn toggle_mode(&mut self, who: Who, right: Right) -> Option<UnixMode> {
        let mode = self.facts.details.as_mut().and_then(|d| d.mode.as_mut())?;
        *mode = mode.toggled(who, right);
        self.mode_error = None;
        self.mode_change.want(*mode)
    }

    /// The item answered the running change (`Ok`: the bits it has now); the bits to send next, if any. An error
    /// puts back the bits the item last had.
    pub(super) fn mode_answered(&mut self, result: Result<UnixMode, ModeError>) -> Option<UnixMode> {
        let (now, error) = match result {
            Ok(mode) => (Some(mode), None),
            Err(e) => (None, Some(e)),
        };
        match self.mode_change.answer(now) {
            Answered::Done => None,
            Answered::Send(next) => Some(next),
            Answered::PutBack(known) => {
                if let Some(details) = &mut self.facts.details {
                    details.mode = known;
                }
                self.mode_error = error;
                None
            }
        }
    }

    /// Starts a hash run; the run and its cancel switch.
    pub(super) fn start_hash(&mut self) -> (HashRun, Control) {
        self.hash.start()
    }

    pub(super) fn cancel_hash(&self) {
        self.hash.cancel();
    }

    pub(super) fn compare(&self) -> Option<&Entity<TextInput>> {
        self.compare.as_ref().map(|(field, _)| field)
    }

    pub(super) fn set_compare(&mut self, field: Entity<TextInput>, subscription: Subscription) {
        self.compare = Some((field, subscription));
    }

    /// Drops the compare field (a new hash gets a new one).
    pub(super) fn clear_compare(&mut self) {
        self.compare = None;
    }
}
