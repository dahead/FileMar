//! Read-only and hidden flags and the three times of items (Set attributes and its undo). A symbolic link
//! or junction is changed itself, not its target, like Explorer's properties do.

use crate::windows::util::WinIo;
use filemar_core::file_ops::attrs::{AttrChange, AttrState, Attributes, HIDDEN, READONLY};
use std::fs::{FileTimes, OpenOptions};
use std::io;
use std::os::windows::fs::{FileTimesExt, MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::time::{Duration, SystemTime};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAGS_AND_ATTRIBUTES, FILE_WRITE_ATTRIBUTES, SetFileAttributesW,
};
use windows::core::PCWSTR;

/// The attributes `SetFileAttributesW` accepts (read-only, hidden, system, archive, temporary, offline, not
/// content indexed); the others (directory, reparse point, …) are not passed back.
pub(super) const SETTABLE: u32 = 0x3127;

pub(crate) struct WindowsAttributes;

impl Attributes for WindowsAttributes {
    fn read(&self, path: &Path) -> io::Result<AttrState> {
        let meta = std::fs::symlink_metadata(path)?;
        let attrs = meta.file_attributes();
        let mut flags = 0;
        if attrs & FILE_ATTRIBUTE_READONLY.0 != 0 {
            flags |= READONLY;
        }
        if attrs & FILE_ATTRIBUTE_HIDDEN.0 != 0 {
            flags |= HIDDEN;
        }
        let seconds = |time: io::Result<SystemTime>| time.ok().and_then(unix_seconds);
        Ok(AttrState {
            flags,
            modified: seconds(meta.modified()),
            accessed: seconds(meta.accessed()),
            created: seconds(meta.created()),
        })
    }

    fn apply(&self, path: &Path, change: &AttrChange) -> io::Result<()> {
        // Times first: when they fail, nothing has changed yet. FILE_WRITE_ATTRIBUTES works on read-only items too;
        // folders open only with backup semantics.
        if change.modified.is_some() || change.accessed.is_some() || change.created.is_some() {
            let mut times = FileTimes::new();
            if let Some(t) = change.modified {
                times = times.set_modified(system_time(t)?);
            }
            if let Some(t) = change.accessed {
                times = times.set_accessed(system_time(t)?);
            }
            if let Some(t) = change.created {
                times = times.set_created(system_time(t)?);
            }
            let flags = FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0;
            let file = OpenOptions::new().access_mode(FILE_WRITE_ATTRIBUTES.0).custom_flags(flags).open(path)?;
            file.set_times(times)?;
        }
        let mask = |flags: u32| {
            (if flags & READONLY != 0 { FILE_ATTRIBUTE_READONLY.0 } else { 0 })
                | (if flags & HIDDEN != 0 { FILE_ATTRIBUTE_HIDDEN.0 } else { 0 })
        };
        let (set, clear) = (mask(change.set), mask(change.clear));
        if set | clear != 0 {
            let old = std::fs::symlink_metadata(path)?.file_attributes() & SETTABLE;
            let new = (old & !clear) | set;
            if new != old {
                let value = FILE_FLAGS_AND_ATTRIBUTES(if new == 0 { FILE_ATTRIBUTE_NORMAL.0 } else { new });
                let wide = super::util::wide_path(path);
                // SAFETY: `wide` is a NUL-terminated UTF-16 path that lives for the call.
                unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), value) }.io()?;
            }
        }
        Ok(())
    }
}

fn system_time(seconds: i64) -> io::Result<SystemTime> {
    let span = Duration::from_secs(seconds.unsigned_abs());
    let time =
        if seconds >= 0 { SystemTime::UNIX_EPOCH.checked_add(span) } else { SystemTime::UNIX_EPOCH.checked_sub(span) };
    time.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, filemar_core::i18n::t("platform.time_out_of_range")))
}

fn unix_seconds(time: SystemTime) -> Option<i64> {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).ok(),
        Err(before) => i64::try_from(before.duration().as_secs()).ok().map(|s| -s),
    }
}
