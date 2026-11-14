//! API 0.9: the jobs a plugin starts itself – work of its own, shown as a card or in the status bar, and the file
//! operations it asks filemar for (`operations`). Their numbers have [`STARTED`] set, so they never meet the
//! numbers filemar gives its requests.

use super::{HostContext, context, lock, read, status, text};
use crate::protocol::{Action, Query};
use filemar_plugin_api::abi::{FmJobStart, FmStatus, JOB_ALL};
use std::ffi::c_void;

/// Set in the number of every job a plugin started.
const STARTED: u64 = 1 << 63;

/// What a job is that the plugin started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    /// Work of the plugin's own.
    Work,
    /// A file operation filemar runs.
    Operation,
}

impl HostContext {
    /// A new job of the plugin's.
    pub(super) fn start(&self, what: Started) -> u64 {
        let job = STARTED | self.shared.new_id();
        lock(&self.started).insert(job, what);
        job
    }

    /// What the job `job` is, if the plugin started it and it has not ended.
    pub(super) fn started(&self, job: u64) -> Option<Started> {
        lock(&self.started).get(&job).copied()
    }

    /// filemar says that the file operation `job` ended.
    pub fn end_started(&self, job: u64) {
        lock(&self.started).remove(&job);
    }
}

pub(super) unsafe extern "C" fn job_start(host: *mut c_void, start: *const FmJobStart, job: *mut u64) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, start) = (context(host), read(start)?);
            if start.flags & !JOB_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let title = text(start.title)?.to_owned();
            let id = ctx.start(Started::Work);
            // The flags of a job are the flags of filemar's progress cards.
            ctx.act(Action::ProgressStart { id, title, flags: start.flags });
            super::write_out(job, id);
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn job_end(host: *mut c_void, job: u64) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    let mut started = lock(&ctx.started);
    if started.get(&job) != Some(&Started::Work) {
        return FmStatus::NOT_FOUND;
    }
    started.remove(&job);
    ctx.act(Action::ProgressEnd(job));
    FmStatus::OK
}

pub(super) unsafe extern "C" fn job_cancel(host: *mut c_void, job: u64) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    if ctx.started(job) != Some(Started::Operation) {
        return FmStatus::NOT_FOUND;
    }
    status(ctx.ask(Query::CancelOperation(job)).map(drop))
}
