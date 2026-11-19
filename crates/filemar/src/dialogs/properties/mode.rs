//! Changing an item's permission bits from the dialog. A click flips one bit of the bits shown now, and the check
//! boxes follow at once; the changes reach the item one after another (a slow server answers the first before the
//! next is sent, only the newest waiting one is kept), and an error puts back the bits the item last had.

use super::super::spawn_worker;
use super::{Msg, PageMsg, Properties, remote_fs};
use gpui::Context;

#[derive(Default)]
pub(in crate::dialogs) struct ModeChange {
    /// The bits the item had at its last answer (put back on an error).
    known: Option<u32>,
    /// A change is on its way to the item.
    running: bool,
    /// Bits to send once the running change answers.
    next: Option<u32>,
}

/// What to do after the item answered a change.
#[derive(Debug, PartialEq, Eq)]
enum Answered {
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
    fn want(&mut self, wanted: u32) -> Option<u32> {
        if self.running {
            self.next = Some(wanted);
            return None;
        }
        self.running = true;
        Some(wanted)
    }

    /// The running change's answer (`Ok`: the bits the item has now).
    fn answer(&mut self, result: Result<u32, ()>) -> Answered {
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

impl Properties {
    /// Flips the permission bits `mask` of the shown item.
    pub(in crate::dialogs) fn toggle_mode(&mut self, mask: u32, cx: &mut Context<Self>) {
        let Some(page) = &mut self.page else { return };
        let Some(mode) = page.details.as_mut().and_then(|d| d.mode.as_mut()) else { return };
        *mode ^= mask;
        page.mode_error = None;
        if let Some(send) = page.mode_change.want(*mode) {
            self.send_mode(send);
        }
        cx.notify();
    }

    /// The item answered the running change (`Ok`: the bits it has now).
    pub(super) fn mode_answered(&mut self, result: Result<u32, String>) {
        let Some(page) = &mut self.page else { return };
        let error = result.as_ref().err().cloned();
        match page.mode_change.answer(result.map_err(drop)) {
            Answered::Done => {}
            Answered::Send(next) => self.send_mode(next),
            Answered::PutBack(known) => {
                if let Some(details) = &mut page.details {
                    details.mode = known;
                }
                page.mode_error = error;
            }
        }
    }

    /// Sets the shown item's bits to `mode` on a worker; the answer comes as [`PageMsg::Mode`].
    fn send_mode(&self, mode: u32) {
        let Some(page) = &self.page else { return };
        let (platform, tx, path, generation) =
            (self.platform, self.tx.clone(), self.paths[page.index].clone(), self.generation);
        spawn_worker("chmod", move || {
            let result = match filemar_core::remote::RemotePath::parse(&path) {
                Some(remote) => remote_fs(&remote).and_then(|fs| fs.set_mode(&remote.path, mode)),
                None => platform.set_permissions(&path, mode),
            };
            let result = result.map(|()| mode).map_err(|e| filemar_core::tf!("props.cannot_change_permissions", e));
            let _ = tx.unbounded_send(Msg::Page(generation, PageMsg::Mode(result)));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Answered, ModeChange};

    /// On a slow server a second click before the first answer sent bits computed from the drawn mode, undoing the
    /// first change, and two chmod threads raced.
    #[test]
    fn a_second_change_waits_for_the_first_and_keeps_it() {
        let mut change = ModeChange::default();
        change.read(Some(0o644));
        assert_eq!(change.want(0o664), Some(0o664));
        assert_eq!(change.want(0o666), None, "waits while the first is on its way");
        assert_eq!(change.want(0o667), None, "only the newest waiting one is kept");
        assert_eq!(change.answer(Ok(0o664)), Answered::Send(0o667));
        assert_eq!(change.answer(Ok(0o667)), Answered::Done);
        assert_eq!(change.want(0o666), Some(0o666), "nothing on its way: sent at once");
    }

    #[test]
    fn a_failed_change_puts_back_the_bits_of_the_last_answer() {
        let mut change = ModeChange::default();
        change.read(Some(0o644));
        change.want(0o664);
        change.want(0o666);
        assert_eq!(change.answer(Ok(0o664)), Answered::Send(0o666));
        assert_eq!(change.answer(Err(())), Answered::PutBack(Some(0o664)));
        assert_eq!(change.want(0o644), Some(0o644), "the next click is sent at once");
    }
}
