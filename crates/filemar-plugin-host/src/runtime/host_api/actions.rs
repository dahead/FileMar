//! Actions a plugin asks of filemar: they are sent at once and never answered directly (progress cards get an id
//! here; their results come as events). File operations are in [`super::ops`].

use super::{context, lock, read, status, text, texts};
use crate::protocol::{Action, Clipboard};
use filemar_plugin_api::abi::{FmClipboard, FmNavigate, FmStatus, FmStr, NAV_SECOND, PROGRESS_ALL};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn set_clipboard(host: *mut c_void, clipboard: *const FmClipboard) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, c) = (context(host), read(clipboard)?);
            let clipboard = Clipboard { text: text(c.text)?.to_owned(), files: texts(c.files)?, cut: c.cut != 0 };
            if clipboard.text.is_empty() && clipboard.files.is_empty() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            ctx.act(Action::SetClipboard(clipboard));
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn navigate(host: *mut c_void, navigate: *const FmNavigate) -> FmStatus {
    // SAFETY: as `set_clipboard`.
    status(unsafe {
        (|| {
            let (ctx, n) = (context(host), read(navigate)?);
            let path = text(n.path)?;
            if path.is_empty() || n.target > NAV_SECOND {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            // filemar selects by name in a real folder and by address in a virtual file system: a plugin of API
            // 0.9 names the item by its full path or its address, an older one by its name.
            let select = text(n.select)?;
            let is_address = filemar_core::virtual_folder::vfs_level(std::path::Path::new(select)).is_some();
            let select = match std::path::Path::new(select).file_name().and_then(|name| name.to_str()) {
                Some(name) if ctx.api_minor >= 9 && !is_address => name,
                _ => select,
            };
            ctx.act(Action::Navigate { path: path.to_owned(), target: n.target, select: select.to_owned() });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn refresh(host: *mut c_void, folder: FmStr) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract).
    status(unsafe {
        (|| {
            let ctx = context(host);
            ctx.act(Action::Refresh(text(folder)?.to_owned()));
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn open(host: *mut c_void, path: FmStr) -> FmStatus {
    // SAFETY: as `refresh`.
    status(unsafe {
        (|| {
            let (ctx, path) = (context(host), text(path)?);
            if path.is_empty() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            ctx.act(Action::Open(super::args::real(path)?.to_owned()));
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn notify(host: *mut c_void, level: u32, title: FmStr, message: FmStr) {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    unsafe {
        let ctx = context(host);
        if let (Ok(title), Ok(message)) = (text(title), text(message)) {
            ctx.act(Action::Notify { level, title: title.to_owned(), text: message.to_owned() });
        }
    }
}

pub(super) unsafe extern "C" fn progress_start(host: *mut c_void, title: FmStr, flags: u32) -> u64 {
    if flags & !PROGRESS_ALL != 0 {
        return 0;
    }
    // SAFETY: as `notify`.
    unsafe {
        let ctx = context(host);
        let id = ctx.shared.new_id();
        let title = text(title).unwrap_or_default().to_owned();
        ctx.act(Action::ProgressStart { id, title, flags });
        id
    }
}

pub(super) unsafe extern "C" fn progress_update(host: *mut c_void, id: u64, fraction: f32, message: FmStr) {
    // SAFETY: as `notify`.
    unsafe {
        let ctx = context(host);
        let fraction = if fraction.is_finite() { fraction.min(1.0) } else { -1.0 };
        let text = text(message).unwrap_or_default().to_owned();
        ctx.act(Action::ProgressUpdate { id, fraction, text });
    }
}

pub(super) unsafe extern "C" fn progress_end(host: *mut c_void, id: u64) {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    lock(&ctx.shared.cancelled).remove(&id);
    ctx.act(Action::ProgressEnd(id));
}

pub(super) unsafe extern "C" fn progress_cancelled(host: *mut c_void, id: u64) -> u32 {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    u32::from(lock(&ctx.shared.cancelled).contains(&id))
}
