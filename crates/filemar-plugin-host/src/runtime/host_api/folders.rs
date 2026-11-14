//! Events a plugin subscribes to and the data it hands over per folder.

use super::{context, id, read, status, text};
use crate::protocol::{Cell, FolderData, FromHost};
use filemar_plugin_api::abi::{EVENT_JOB_PROGRESS, EVENT_OPERATION_PROGRESS, FmFolderData, FmStatus, FmStr, events_of};
use std::ffi::c_void;

/// Most items (and most cells) one folder's data may name (a folder rarely has more; filemar's lists handle a few hundred thousand).
const MAX_ITEMS: usize = 1 << 20;

pub(super) unsafe extern "C" fn subscribe(host: *mut c_void, events: u32) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    // Events newer than the plugin's API version are unknown to it.
    if events & !events_of(ctx.api_minor) != 0 {
        return FmStatus::UNSUPPORTED;
    }
    // filemar knows the progress of a plugin's file operations under one name, whatever the plugin's version
    // calls it.
    let progress = if events & EVENT_JOB_PROGRESS != 0 { EVENT_OPERATION_PROGRESS } else { 0 };
    let events = events & !EVENT_JOB_PROGRESS | progress;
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
            let (cell_names, cell_columns, cell_texts) =
                (d.cell_names.as_slice(), d.cell_columns.as_slice(), d.cell_texts.as_slice());
            let count = cell_names.len();
            if cell_columns.len() != count || cell_texts.len() != count || count > MAX_ITEMS {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let cells = (0..count)
                .map(|i| {
                    Ok(Cell {
                        name: text(cell_names[i])?.to_owned(),
                        column: id(cell_columns[i])?.to_owned(),
                        text: text(cell_texts[i])?.to_owned(),
                    })
                })
                .collect::<Result<Vec<_>, FmStatus>>()?;
            let data = FolderData { folder: folder.to_owned(), marks, status: text(d.status)?.to_owned(), cells };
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
