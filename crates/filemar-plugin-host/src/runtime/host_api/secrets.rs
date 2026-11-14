//! Stored secrets (API 0.9): the plugin's passwords in the user's credential store, reached from the host process
//! itself (`Platform::secret_*`) – a password never passes filemar's IPC. Each plugin has its own entries, named
//! "filemar plugin <plugin id>: <key>". The calls block the plugin's calling thread.

use super::{HostContext, context, id, status, text};
use crate::protocol::LogLevel;
use filemar_plugin_api::abi::{FmStatus, FmStr, FmStrSink, SECRET_MAX_BYTES};
use std::ffi::c_void;
use std::io;

impl HostContext {
    /// The name of the plugin's entry `key` in the credential store; `None` once the plugin is shut down.
    fn secret_name(&self, key: &str) -> Option<String> {
        self.is_open().then(|| format!("filemar plugin {}: {key}", self.id))
    }

    /// `UNSUPPORTED` for a missing store; else the reason goes to the plugin's log and the call fails.
    fn secret_error(&self, what: &str, key: &str, e: &io::Error) -> FmStatus {
        if e.kind() == io::ErrorKind::Unsupported {
            return FmStatus::UNSUPPORTED;
        }
        self.log(LogLevel::Warn, format!("{what} the secret \"{key}\" failed: {e}"));
        FmStatus::FAILED
    }
}

pub(super) unsafe extern "C" fn secret_set(host: *mut c_void, key: FmStr, value: FmStr) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, key, value) = (context(host), id(key)?, text(value)?);
            if value.len() > SECRET_MAX_BYTES {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let name = ctx.secret_name(key).ok_or(FmStatus::FAILED)?;
            let _hosted = ctx.hosted();
            filemar_platform::current().secret_set(&name, value).map_err(|e| ctx.secret_error("Storing", key, &e))
        })()
    })
}

pub(super) unsafe extern "C" fn secret_get(
    host: *mut c_void,
    key: FmStr,
    user: *mut c_void,
    sink: FmStrSink,
) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract); the value is borrowed for the sink call only and
    // overwritten when it is dropped.
    status(unsafe {
        (|| {
            let (ctx, key) = (context(host), id(key)?);
            let name = ctx.secret_name(key).ok_or(FmStatus::FAILED)?;
            let _hosted = ctx.hosted();
            let stored =
                filemar_platform::current().secret_get(&name).map_err(|e| ctx.secret_error("Reading", key, &e))?;
            let secret = stored.ok_or(FmStatus::NOT_FOUND)?;
            sink(user, FmStr::new(&secret));
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn secret_delete(host: *mut c_void, key: FmStr) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, key) = (context(host), id(key)?);
            let name = ctx.secret_name(key).ok_or(FmStatus::FAILED)?;
            let _hosted = ctx.hosted();
            filemar_platform::current().secret_delete(&name).map_err(|e| ctx.secret_error("Removing", key, &e))
        })()
    })
}
