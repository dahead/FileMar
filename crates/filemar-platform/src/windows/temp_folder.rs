//! The system's part of the temporary folder (common `temp_dir`): `%TEMP%` is the user's own folder already.

use crate::common::temp_dir::TempRules;
use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle, RawHandle};
use std::path::Path;
use windows::Win32::Foundation::{ERROR_INVALID_PARAMETER, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

pub(crate) struct NativeTemp;

impl TempRules for NativeTemp {
    /// Creates `dir`; fails when it exists.
    fn create_private(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir(dir)
    }

    fn process_runs(&self, pid: u32) -> bool {
        // SAFETY: plain call; the handle is owned and closed below.
        let handle = match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
            Ok(handle) => handle,
            // No process has this id. Any other failure (no access to an elevated filemar) counts as running.
            Err(e) => return e.code() != ERROR_INVALID_PARAMETER.to_hresult(),
        };
        // SAFETY: `handle` is an open process handle; a wait of zero returns at once.
        let running = unsafe { WaitForSingleObject(handle, 0) } == WAIT_TIMEOUT;
        // SAFETY: `handle` was just opened and is owned by nothing else; dropping the owner closes it.
        drop(unsafe { OwnedHandle::from_raw_handle(handle.0 as RawHandle) });
        running
    }

    /// A real folder, not a link or junction.
    fn is_own_folder(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
    }
}
