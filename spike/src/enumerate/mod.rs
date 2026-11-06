//! Directory enumeration that streams batches of entries to a callback.

use crate::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_REPARSE, Listing};
use std::path::Path;
use std::time::UNIX_EPOCH;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

/// Entries per streamed batch.
pub const BATCH_SIZE: usize = 2048;

/// The first batch is small so the first screen of rows appears after the first kernel call.
pub const FIRST_BATCH_SIZE: usize = 256;

/// Collects entries and hands them out in batches: a small first one, then `BATCH_SIZE`.
pub struct Sink<'a> {
    pub batch: Listing,
    on_batch: &'a mut dyn FnMut(Listing),
    sent_any: bool,
}

impl<'a> Sink<'a> {
    pub fn new(on_batch: &'a mut dyn FnMut(Listing)) -> Self {
        Self { batch: Listing::with_capacity(FIRST_BATCH_SIZE), on_batch, sent_any: false }
    }

    /// Current batch size limit.
    pub fn limit(&self) -> usize {
        if self.sent_any { BATCH_SIZE } else { FIRST_BATCH_SIZE }
    }

    /// Sends the batch if it reached the limit.
    pub fn maybe_flush(&mut self) {
        if self.batch.len() >= self.limit() {
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        if !self.batch.is_empty() {
            self.sent_any = true;
            (self.on_batch)(std::mem::replace(&mut self.batch, Listing::with_capacity(BATCH_SIZE)));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Platform-independent baseline: `std::fs::read_dir` + `metadata`.
    Std,
    /// Windows: `GetFileInformationByHandleEx(FileFullDirectoryInfo)` with a large buffer.
    #[cfg(windows)]
    FullDirInfo,
    /// Windows: `FindFirstFileExW(FindExInfoBasic, FIND_FIRST_EX_LARGE_FETCH)`.
    #[cfg(windows)]
    FindFirstEx,
    /// Linux: `getdents64` with a large buffer, then `statx` per batch in parallel.
    #[cfg(target_os = "linux")]
    Getdents,
}

impl Method {
    pub fn all() -> Vec<Method> {
        vec![
            #[cfg(windows)]
            Method::FullDirInfo,
            #[cfg(windows)]
            Method::FindFirstEx,
            #[cfg(target_os = "linux")]
            Method::Getdents,
            Method::Std,
        ]
    }

    /// The fastest method on this platform (used by the UI).
    pub fn best() -> Method {
        Method::all()[0]
    }

    pub fn name(self) -> &'static str {
        match self {
            Method::Std => "std::fs::read_dir",
            #[cfg(windows)]
            Method::FullDirInfo => "GetFileInformationByHandleEx",
            #[cfg(windows)]
            Method::FindFirstEx => "FindFirstFileExW",
            #[cfg(target_os = "linux")]
            Method::Getdents => "getdents64 + statx",
        }
    }
}

/// Lists `dir`, calling `on_batch` for every batch of up to `BATCH_SIZE` entries.
/// `.` and `..` are skipped.
pub fn enumerate(dir: &Path, method: Method, on_batch: &mut dyn FnMut(Listing)) -> std::io::Result<()> {
    match method {
        Method::Std => enumerate_std(dir, on_batch),
        #[cfg(windows)]
        Method::FullDirInfo => windows::enumerate_full_dir_info(dir, on_batch),
        #[cfg(windows)]
        Method::FindFirstEx => windows::enumerate_find_first_ex(dir, on_batch),
        #[cfg(target_os = "linux")]
        Method::Getdents => linux::enumerate_getdents(dir, on_batch),
    }
}

fn enumerate_std(dir: &Path, on_batch: &mut dyn FnMut(Listing)) -> std::io::Result<()> {
    let mut sink = Sink::new(on_batch);
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(meta) = entry.metadata() else { continue };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let mut attrs = 0;
        if meta.is_dir() {
            attrs |= ATTR_DIRECTORY;
        }
        if meta.file_type().is_symlink() {
            attrs |= ATTR_REPARSE;
        }
        if name.starts_with('.') {
            attrs |= ATTR_HIDDEN;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64);
        let size = if meta.is_dir() { 0 } else { meta.len() };
        sink.batch.push_str(&name, attrs, size, mtime);
        sink.maybe_flush();
    }
    sink.flush();
    Ok(())
}
