//! Window actions, answered by filemar with their real outcome (blocking, see
//! [`super::HostContext::query`]).

use super::{context, text};
use crate::protocol::Query;
use filemar_plugin_api::abi::{FmStatus, FmStr, WINDOW_CLOSE, WINDOW_FOCUS};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn window_action(host: *mut c_void, window: FmStr, kind: u32) -> FmStatus {
    if kind != WINDOW_FOCUS && kind != WINDOW_CLOSE {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: our pointer and a borrowed string (ABI contract).
    super::status(unsafe {
        (|| context(host).ask(Query::WindowAction { window: text(window)?.to_owned(), kind }).map(drop))()
    })
}
