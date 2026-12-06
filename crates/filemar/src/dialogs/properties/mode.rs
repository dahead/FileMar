//! Changing an item's permission bits from the dialog. A click flips one bit of the bits shown now, and the check
//! boxes follow at once; the changes reach the item one after another (a slow server answers the first before the
//! next is sent, only the newest waiting one is kept), and an error puts back the bits the item last had.

use filemar_fs::listing::UnixMode;
use std::{fmt, io};

#[derive(Default)]
pub(super) struct ModeChange {
    /// The bits the item had at its last answer (put back on an error).
    known: Option<UnixMode>,
    sending: Sending,
}

/// Whether a change is on its way to the item.
#[derive(Default)]
enum Sending {
    #[default]
    Idle,
    /// A change is on its way; `next` goes once it answers.
    Busy { next: Option<UnixMode> },
}

/// What to do after the item answered a change.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answered {
    /// Nothing waits.
    Done,
    /// Send these bits next.
    Send(UnixMode),
    /// The change failed: show these bits again (what the item had at its last answer).
    PutBack(Option<UnixMode>),
}

/// Why the item's bits could not be changed.
#[derive(Debug)]
pub(super) enum ModeError {
    /// Items inside an archive have no bits of their own to change.
    InArchive,
    Failed(io::Error),
}

impl fmt::Display for ModeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self {
            ModeError::InArchive => filemar_i18n::t("common.not_on_this_computer").to_owned(),
            ModeError::Failed(e) => e.to_string(),
        };
        f.write_str(&filemar_i18n::tf!("props.cannot_change_permissions", reason))
    }
}

impl ModeChange {
    /// The item's bits as read with its details.
    pub(super) fn read(&mut self, mode: Option<UnixMode>) {
        self.known = mode;
    }

    /// The user wants the item to have `wanted`: the bits to send now, or `None` while a change is on its way (they
    /// follow its answer).
    pub(super) fn want(&mut self, wanted: UnixMode) -> Option<UnixMode> {
        match &mut self.sending {
            Sending::Busy { next } => {
                *next = Some(wanted);
                None
            }
            Sending::Idle => {
                self.sending = Sending::Busy { next: None };
                Some(wanted)
            }
        }
    }

    /// The running change's answer (`Some`: the bits the item has now; `None`: it failed).
    pub(super) fn answer(&mut self, now: Option<UnixMode>) -> Answered {
        let Some(mode) = now else {
            self.sending = Sending::Idle;
            return Answered::PutBack(self.known);
        };
        self.known = Some(mode);
        match std::mem::take(&mut self.sending) {
            Sending::Busy { next: Some(next) } => {
                self.sending = Sending::Busy { next: None };
                Answered::Send(next)
            }
            Sending::Busy { next: None } | Sending::Idle => Answered::Done,
        }
    }
}
