//! Actions a plugin asks of filemar: they are sent at once and never answered directly. File operations are in
//! [`super::operations`], work of the plugin's own in [`super::job_start`].

use super::{context, read, status, text, texts};
use crate::protocol::{Action, Clipboard};
use filemar_plugin_api::abi::{FmClipboard, FmNavigate, FmStatus, FmStr, NAV_SECOND};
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
            // filemar selects by name in a real folder and by address among nodes; the plugin names the item by
            // its full path or its address.
            let select = text(n.select)?;
            let is_address = filemar_core::virtual_folder::vfs_level(std::path::Path::new(select)).is_some();
            let select = match std::path::Path::new(select).file_name().and_then(|name| name.to_str()) {
                Some(name) if !is_address => name,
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
            ctx.act(Action::Open(path.to_owned()));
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
