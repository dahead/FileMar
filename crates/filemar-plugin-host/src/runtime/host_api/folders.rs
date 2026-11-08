//! Events a plugin subscribes to and the data it hands over per folder.

use super::{context, read, status, text};
use crate::protocol::{FolderData, FromHost};
use filemar_plugin_api::abi::{EVENT_ALL, FmFolderData, FmStatus, FmStr};
use std::ffi::c_void;

/// Most items one folder's data may name (a folder rarely has more; filemar's lists handle a few hundred thousand).
const MAX_ITEMS: usize = 1 << 20;

pub(super) unsafe extern "C" fn subscribe(host: *mut c_void, events: u32) -> FmStatus {
    if events & !EVENT_ALL != 0 {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    ctx.subscribed.store(events, std::sync::atomic::Ordering::Relaxed);
    ctx.send(FromHost::Subscribe { plugin: ctx.plugin, events });
    FmStatus::OK
}

pub(super) unsafe extern "C" fn set_folder_data(host: *mut c_void, data: *const FmFolderData) -> FmStatus {
    // SAFETY: our pointer and data valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, d) = (context(host), read(data)?);
            let (names, marks) = (d.names.as_slice(), d.marks.as_slice());
            if names.len() != marks.len() || names.len() > MAX_ITEMS {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let folder = text(d.folder)?;
            if folder.is_empty() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let marks = names
                .iter()
                .zip(marks)
                .map(|(&name, &mark)| Ok((text(name)?.to_owned(), text(mark)?.to_owned())))
                .collect::<Result<Vec<_>, FmStatus>>()?;
            let data = FolderData { folder: folder.to_owned(), marks, status: text(d.status)?.to_owned() };
            ctx.send(FromHost::FolderData { plugin: ctx.plugin, data });
            Ok(())
        })()
    })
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
