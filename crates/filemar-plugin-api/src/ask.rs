//! The functions of [`crate::abi::FmPluginApi`] for requests about nodes (API 0.9): each reads its request, calls
//! the plugin's method and hands an answer given at once to the host's answer function for that request.

use crate::abi::FmWriteRequest;
use crate::abi::{FmChildrenRequest, FmDescribeRequest, FmReadRequest, FmResolveRequest, FmStatRequest, FmStatus};
use crate::export::{Instance, panic_text};
use crate::host::Error;
use crate::{Answer, Children, ChildrenRequest, DescribeRequest, Host, Plugin, ReadRequest, ResolveRequest};
use crate::{StatRequest, WriteRequest};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Calls `method` with `request` and answers the job `job` with `send` unless the plugin answers later.
///
/// # Safety
/// `plugin` must be the `Instance<P>` of `init`, alive, and no other call into the plugin may run.
unsafe fn run<P: Plugin, R, T>(
    plugin: *mut c_void,
    request: Option<(u64, R)>,
    method: impl FnOnce(&mut P, &R) -> Answer<T>,
    send: impl FnOnce(&Host, u64, T) -> Result<(), Error>,
) -> FmStatus {
    let instance = plugin.cast::<Instance<P>>();
    let (Some((job, request)), false) = (request, instance.is_null()) else { return FmStatus::INVALID_ARGUMENT };
    // SAFETY: guaranteed by the caller: our instance, and the only reference to its plugin.
    let (host, plugin) = unsafe { ((*instance).host, &mut (*instance).plugin) };
    let sent = match catch_unwind(AssertUnwindSafe(|| method(plugin, &request))) {
        Ok(Answer::Now(answer)) => send(&host, job, answer),
        Ok(Answer::Later) => Ok(()),
        Ok(Answer::Error(text)) => host.answer_error(job, &text),
        Ok(Answer::Refused) => return FmStatus::UNSUPPORTED,
        Err(panic) => {
            host.error(&format!("panicked in a request: {}", panic_text(&*panic)));
            return FmStatus::FAILED;
        }
    };
    sent.map_or_else(|e| e.0, |()| FmStatus::OK)
}

pub(crate) unsafe extern "C" fn children<P: Plugin>(plugin: *mut c_void, raw: *const FmChildrenRequest) -> FmStatus {
    // SAFETY: the host's request, valid for the call; `plugin` as `run` needs it (ABI contract).
    unsafe {
        let request = ChildrenRequest::from_abi(raw).map(|r| (r.job, r));
        run(plugin, request, P::children, |host, job, answer| match answer {
            Children::Nodes(nodes) => host.answer_nodes(job, &nodes, true),
            Children::Message { text, command } => host.answer_message(job, &text, &command),
        })
    }
}

pub(crate) unsafe extern "C" fn describe<P: Plugin>(plugin: *mut c_void, raw: *const FmDescribeRequest) -> FmStatus {
    // SAFETY: as `children`.
    unsafe {
        let request = DescribeRequest::from_abi(raw).map(|r| (r.job, r));
        run(plugin, request, P::describe, |host, job, answer| host.answer_description(job, &answer))
    }
}

pub(crate) unsafe extern "C" fn resolve<P: Plugin>(plugin: *mut c_void, raw: *const FmResolveRequest) -> FmStatus {
    // SAFETY: as `children`.
    unsafe {
        let request = ResolveRequest::from_abi(raw).map(|r| (r.job, r));
        run(plugin, request, |p: &mut P, r| p.resolve(r), |host, job, answer| host.answer_address(job, &answer))
    }
}

pub(crate) unsafe extern "C" fn stat<P: Plugin>(plugin: *mut c_void, raw: *const FmStatRequest) -> FmStatus {
    // SAFETY: as `children`.
    unsafe {
        let request = StatRequest::from_abi(raw).map(|r| (r.job, r));
        run(plugin, request, P::stat, |host, job, answer| host.answer_nodes(job, &[answer], true))
    }
}

pub(crate) unsafe extern "C" fn read<P: Plugin>(plugin: *mut c_void, raw: *const FmReadRequest) -> FmStatus {
    // SAFETY: as `children`.
    unsafe {
        let request = ReadRequest::from_abi(raw).map(|r| (r.job, r));
        run(plugin, request, P::read, |host, job, answer| host.answer_bytes(job, &answer))
    }
}

pub(crate) unsafe extern "C" fn write<P: Plugin>(plugin: *mut c_void, raw: *const FmWriteRequest) -> FmStatus {
    // SAFETY: as `children`.
    unsafe {
        let request = WriteRequest::from_abi(raw).map(|r| (r.job, r));
        run(plugin, request, |p: &mut P, r| p.write(r), |host, job, ()| host.answer_done(job))
    }
}
