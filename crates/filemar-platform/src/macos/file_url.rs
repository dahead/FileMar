//! Files as macOS' frameworks name them: a path as a file URL, and the facts (resource values) a URL answers.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSDate, NSError, NSNumber, NSURL, NSURLResourceKey};
use std::io;
use std::path::Path;

/// The URL of the file or folder at `path`; an error for a path no URL can name.
pub(super) fn of(path: &Path) -> io::Result<Retained<NSURL>> {
    NSURL::from_file_path(path).ok_or_else(|| io::ErrorKind::InvalidInput.into())
}

/// `error` in the system's own words.
pub(super) fn failure(error: &NSError) -> io::Error {
    io::Error::other(error.localizedDescription().to_string())
}

fn value(url: &NSURL, key: &NSURLResourceKey) -> Option<Retained<AnyObject>> {
    let mut value = None;
    // SAFETY: every key's value is an object, whose class the callers check.
    unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
    value
}

/// Whether `url` answers yes to `key`; `None` when it does not answer.
pub(super) fn flag(url: &NSURL, key: &NSURLResourceKey) -> Option<bool> {
    Some(value(url, key)?.downcast_ref::<NSNumber>()?.as_bool())
}

/// The time `url` has under `key`, in seconds since 1970.
pub(super) fn time(url: &NSURL, key: &NSURLResourceKey) -> Option<i64> {
    Some(value(url, key)?.downcast_ref::<NSDate>()?.timeIntervalSince1970() as i64)
}
