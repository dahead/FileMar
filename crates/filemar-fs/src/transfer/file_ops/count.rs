//! Counting a copy or move on a thread of its own while the copy runs: the first byte is copied at once, and the
//! progress shows a percentage once every source is counted ([`Progress::set_counting`]). Where listing is slow
//! (a server), everything is counted first instead. A source the transfer
//! finishes without copying it (moved by a rename, skipped, refused) is dropped from the count – or, when it was
//! counted already, booked as done – so the percentage still ends at 100.

use super::progress::Progress;
use super::totals::Totals;
use crate::control::Control;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Clone, Copy)]
enum State {
    Pending,
    Counting,
    Counted(Totals),
    /// Finished by the transfer without copying: its count is not wanted (any more).
    Dropped,
}

/// The count of each top-level source of one operation.
pub(super) struct Counts {
    states: Mutex<Vec<State>>,
    /// A child of the operation's control, cancelled when the transfer is over: the count thread stops with it, and
    /// with the operation.
    stop: Control,
}

impl Counts {
    pub(super) fn new(sources: usize, control: &Control) -> Self {
        Counts { states: Mutex::new(vec![State::Pending; sources]), stop: control.child() }
    }

    fn states(&self) -> MutexGuard<'_, Vec<State>> {
        self.states.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Counts every source in order (`count`: the totals of source `i`, partial once the control is cancelled)
    /// and adds its totals to `progress`; ends the counting state when done.
    fn count(&self, count: &Count, control: &Control, progress: &Progress) {
        let sources = self.states().len();
        for i in 0..sources {
            if self.stop.is_cancelled() {
                break;
            }
            {
                let mut states = self.states();
                if !matches!(states[i], State::Pending) {
                    continue;
                }
                states[i] = State::Counting;
            }
            // Stopped, the count is partial: the transfer's end replaces it ([`Progress::totals_from_done`] below),
            // and after a cancel it no longer matters.
            let t = count(i, &self.stop);
            let mut states = self.states();
            if matches!(states[i], State::Counting) {
                states[i] = State::Counted(t);
                progress.add_totals(t.bytes, t.items);
            }
        }
        // The transfer ended before the count did: what it did is all there was.
        if self.stop.is_cancelled() && !control.is_cancelled() {
            progress.totals_from_done();
        }
        progress.set_counting(false);
    }

    /// The transfer finished source `i` without copying it: the totals to book as done (counted already), or
    /// `None` (it is left out of the count).
    pub(super) fn settle(&self, i: usize) -> Option<Totals> {
        match std::mem::replace(&mut self.states()[i], State::Dropped) {
            State::Counted(t) => Some(t),
            _ => None,
        }
    }
}

/// The totals of source `i` (stopped early once the control is cancelled).
pub(super) type Count<'a> = dyn Fn(usize, &Control) -> Totals + Sync + 'a;

/// Runs `transfer` while a thread of its own counts the `sources` (`threaded`), or counts first.
pub(super) fn counted<R>(
    sources: usize,
    count: &Count,
    threaded: bool,
    control: &Control,
    progress: &Progress,
    transfer: impl FnOnce(&Counts) -> R,
) -> R {
    let counts = Counts::new(sources, control);
    progress.set_counting(true);
    std::thread::scope(|scope| {
        let thread = match threaded {
            true => std::thread::Builder::new()
                .name("count".into())
                .spawn_scoped(scope, || counts.count(count, control, progress))
                .is_ok(),
            false => false,
        };
        if !thread {
            counts.count(count, control, progress);
        }
        let result = transfer(&counts);
        counts.stop.cancel();
        result
    })
}
