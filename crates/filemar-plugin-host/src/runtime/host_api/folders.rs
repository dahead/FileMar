//! Events a plugin subscribes to, and removing the data it handed over per folder ([`super::folder_parts`] sets it).

use super::{context, status, text};
use crate::protocol::FromHost;
use filemar_plugin_api::abi::{EVENT_ALL, FmStatus, FmStr};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn subscribe(host: *mut c_void, events: u32) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    if events & !EVENT_ALL != 0 {
        return FmStatus::UNSUPPORTED;
    }
    ctx.subscribed.store(events, std::sync::atomic::Ordering::Relaxed);
    ctx.send(FromHost::Subscribe { plugin: ctx.plugin, events });
    FmStatus::OK
}

pub(super) unsafe extern "C" fn clear_folder_data(host: *mut c_void, folder: FmStr) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract).
    status(unsafe {
        (|| {
            let ctx = context(host);
            ctx.send(FromHost::ClearFolder { plugin: ctx.plugin, folder: text(folder)?.to_owned() });
            Ok(())
        })()
    })
}
