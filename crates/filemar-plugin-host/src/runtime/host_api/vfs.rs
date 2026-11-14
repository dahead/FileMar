//! API 0.9: virtual file systems – naming levels, batches and addresses that come later, changed entries, the
//! levels filemar holds.

use super::{context, id, status, text};
use crate::protocol::{Contribution, EntryList, FromHost, Provided, Query, Reply};
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{FmEntry, FmProvided, FmStatus, FmStr, FmStrList, FmStrListSink, FmStrSink};
use std::ffi::c_void;

/// Whether `scheme` may name a virtual file system: a lowercase ASCII letter, then letters, digits, `+`, `-` and
/// `.`; at most 32 bytes.
pub(super) fn valid_scheme(scheme: &str) -> bool {
    let b = scheme.as_bytes();
    (1..=32).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter().all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.'))
}

pub(super) unsafe extern "C" fn entries_path(
    host: *mut c_void,
    folder: FmStr,
    segments: FmStrList,
    user: *mut c_void,
    sink: FmStrSink,
) -> FmStatus {
    // SAFETY: our pointer, borrowed strings and the plugin's sink (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, folder) = (context(host), id(folder)?);
            let has_scheme = matches!(
                ctx.registry().get(folder),
                Some(Contribution::VirtualFolder(v)) if !v.scheme.is_empty()
            );
            if !has_scheme {
                return Err(FmStatus::NOT_FOUND);
            }
            let segments = segments.as_slice().iter().map(|&s| text(s)).collect::<Result<Vec<_>, _>>()?;
            let path = filemar_core::chain::path(&ctx.id, folder, &segments);
            sink(user, FmStr::new(&path));
            Ok(())
        })()
    })
}

/// Copies an answer of a plugin (`DATA_ENTRIES`, `DATA_MESSAGE`, `DATA_PATH`, `DATA_ERROR`), logging what is wrong.
///
/// # Safety
/// `data` must be null or valid for the call.
unsafe fn answer(ctx: &super::HostContext, data: *const FmProvided) -> Result<Provided, FmStatus> {
    // SAFETY: forwarded.
    match unsafe { crate::runtime::provide::copy(data) } {
        Ok(Some(provided)) => Ok(provided),
        Ok(None) => Err(FmStatus::INVALID_ARGUMENT),
        Err(e) => {
            ctx.log(crate::protocol::LogLevel::Error, format!("answer of a virtual file system: {e}"));
            Err(FmStatus::INVALID_ARGUMENT)
        }
    }
}

pub(super) unsafe extern "C" fn set_entries(
    host: *mut c_void,
    job: u64,
    batch: *const FmProvided,
    done: u32,
) -> FmStatus {
    // SAFETY: our pointer and an answer valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let ctx = context(host);
            let data = answer(ctx, batch)?;
            if !matches!(data, Provided::Entries(_) | Provided::Message { .. } | Provided::Error(_)) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let done = done != 0 || !matches!(data, Provided::Entries(_));
            if !ctx.job_is_open(job) {
                return Err(FmStatus::NOT_FOUND);
            }
            if done {
                ctx.close_job(job);
            }
            ctx.send(FromHost::Entries { plugin: ctx.plugin, job, data, done });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn resolved(host: *mut c_void, job: u64, data: *const FmProvided) -> FmStatus {
    // SAFETY: as `set_entries`.
    status(unsafe {
        (|| {
            let ctx = context(host);
            let data = answer(ctx, data)?;
            if !matches!(data, Provided::Path(_) | Provided::Error(_)) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            if !ctx.job_is_open(job) {
                return Err(FmStatus::NOT_FOUND);
            }
            ctx.close_job(job);
            ctx.send(FromHost::Resolved { plugin: ctx.plugin, job, data });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn entries_changed(
    host: *mut c_void,
    path: FmStr,
    added: *const FmEntry,
    added_count: usize,
    changed: *const FmEntry,
    changed_count: usize,
    removed: FmStrList,
) -> FmStatus {
    // SAFETY: our pointer and entries, strings and lists valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, path) = (context(host), text(path)?);
            let own = virtual_folder::plugin_folder(std::path::Path::new(path)).is_some_and(|p| p.plugin == ctx.id);
            if !own {
                return Err(FmStatus::NOT_FOUND);
            }
            let copy = |ptr, count| -> Result<EntryList, FmStatus> {
                crate::runtime::entries::copy_entries(ptr, count).map_err(|e| {
                    ctx.log(crate::protocol::LogLevel::Error, format!("entries_changed: {e}"));
                    FmStatus::INVALID_ARGUMENT
                })
            };
            let (added, changed) = (copy(added, added_count)?, copy(changed, changed_count)?);
            let removed = removed.as_slice().iter().map(|&s| text(s).map(str::to_owned)).collect::<Result<_, _>>()?;
            ctx.send(FromHost::EntriesChanged { plugin: ctx.plugin, path: path.to_owned(), added, changed, removed });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn get_held_folders(
    host: *mut c_void,
    user: *mut c_void,
    sink: FmStrListSink,
) -> FmStatus {
    // SAFETY: our pointer and the plugin's sink (ABI contract).
    status(unsafe {
        (|| {
            let Reply::Paths(paths) = context(host).fetch(Query::HeldFolders)? else { return Err(FmStatus::FAILED) };
            let list: Vec<FmStr> = paths.iter().map(|p| FmStr::new(p)).collect();
            sink(user, FmStrList::new(&list));
            Ok(())
        })()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn schemes_are_lowercase_names() {
        assert!(super::valid_scheme("sftp") && super::valid_scheme("svn+ssh") && super::valid_scheme("a.b-1"));
        assert!(!super::valid_scheme("") && !super::valid_scheme("SFTP") && !super::valid_scheme("1x"));
        assert!(!super::valid_scheme("a:b") && !super::valid_scheme(&"a".repeat(33)));
    }
}
