//! Changing an item's permission bits from the dialog. A click flips one bit of the bits shown now, and the check
//! boxes follow at once; the changes reach the item one after another (a slow server answers the first before the
//! next is sent, only the newest waiting one is kept), and an error puts back the bits the item last had.

#[derive(Default)]
pub(super) struct ModeChange {
    /// The bits the item had at its last answer (put back on an error).
    known: Option<u32>,
    /// A change is on its way to the item.
    running: bool,
    /// Bits to send once the running change answers.
    next: Option<u32>,
}

/// What to do after the item answered a change.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answered {
    /// Nothing waits.
    Done,
    /// Send these bits next.
    Send(u32),
    /// The change failed: show these bits again (what the item had at its last answer).
    PutBack(Option<u32>),
}

impl ModeChange {
    /// The item's bits as read with its details.
    pub(super) fn read(&mut self, mode: Option<u32>) {
        self.known = mode;
    }

    /// The user wants the item to have `wanted`: the bits to send now, or `None` while a change is on its way (they
    /// follow its answer).
    pub(super) fn want(&mut self, wanted: u32) -> Option<u32> {
        if self.running {
            self.next = Some(wanted);
            return None;
        }
        self.running = true;
        Some(wanted)
    }

    /// The running change's answer (`Ok`: the bits the item has now).
    pub(super) fn answer(&mut self, result: Result<u32, ()>) -> Answered {
        match result {
            Ok(mode) => {
                self.known = Some(mode);
                match self.next.take() {
                    Some(next) => Answered::Send(next),
                    None => {
                        self.running = false;
                        Answered::Done
                    }
                }
            }
            Err(()) => {
                *self = ModeChange { known: self.known, ..Default::default() };
                Answered::PutBack(self.known)
            }
        }
    }
}
