//! Read-only flag and times of items (`OP_SET_ATTRIBUTES` and its undo). Read-only means no write bits: setting it
//! clears all three, clearing it gives the owner the write bit back (like `chmod u+w`). Linux hides items by a
//! leading dot, so the hidden flag and the creation time (which no call can set) are unsupported. Symbolic links
//! are followed, as `chmod` does.

use crate::trash_id::{self, Decoded};
use filemar_core::file_ops::attrs::{AttrChange, AttrState, Attributes, HIDDEN, READONLY};
use rustix::fs::{AtFlags, CWD, Timestamps, UTIME_OMIT};
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::time::SystemTime;

const WRITE_BITS: u32 = 0o222;
const OWNER_WRITE: u32 = 0o200;

pub struct UnixAttributes;

impl Attributes for UnixAttributes {
    fn read(&self, path: &Path) -> io::Result<AttrState> {
        let meta = std::fs::metadata(path)?;
        Ok(AttrState {
            flags: if meta.mode() & WRITE_BITS == 0 { READONLY } else { 0 },
            modified: Some(meta.mtime()),
            accessed: Some(meta.atime()),
            created: meta.created().ok().and_then(unix_seconds),
        })
    }

    fn apply(&self, path: &Path, change: &AttrChange) -> io::Result<()> {
        if (change.set | change.clear) & HIDDEN != 0 || change.created.is_some() {
            return Err(unsupported());
        }
        // Times first: when they fail, nothing has changed yet.
        if change.modified.is_some() || change.accessed.is_some() {
            let times =
                Timestamps { last_access: timespec(change.accessed), last_modification: timespec(change.modified) };
            rustix::fs::utimensat(CWD, path, &times, AtFlags::empty())?;
        }
        if (change.set | change.clear) & READONLY != 0 {
            let mode = std::fs::metadata(path)?.mode() & 0o7777;
            let new = if change.set & READONLY != 0 { mode & !WRITE_BITS } else { mode | OWNER_WRITE };
            if new != mode {
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(new))?;
            }
        }
        Ok(())
    }
}

fn timespec(seconds: Option<i64>) -> rustix::fs::Timespec {
    match seconds {
        Some(tv_sec) => rustix::fs::Timespec { tv_sec, tv_nsec: 0 },
        None => rustix::fs::Timespec { tv_sec: 0, tv_nsec: UTIME_OMIT },
    }
}

fn unix_seconds(time: SystemTime) -> Option<i64> {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).ok(),
        Err(before) => i64::try_from(before.duration().as_secs()).ok().map(|s| -s),
    }
}

fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, filemar_core::i18n::t("Not supported on this system"))
}

/// The text form of a trash id (its bytes).
pub fn trash_id_text(id: &OsStr) -> String {
    trash_id::encode(id.to_str(), id.as_bytes().iter().map(|&b| u16::from(b)), 2)
}

/// The trash id a text form from [`trash_id_text`] stands for.
pub fn trash_id_from_text(text: &str) -> Option<OsString> {
    Some(match trash_id::decode(text, 2)? {
        Decoded::Text(text) => OsString::from(text),
        Decoded::Units(units) => OsString::from_vec(units.into_iter().map(|u| u as u8).collect()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn attrs_round_trip(path: &Path) {
        let a = UnixAttributes;
        let before = a.read(path).unwrap();
        assert_eq!(before.flags, 0);
        let change = AttrChange { set: READONLY, modified: Some(1_000_000), accessed: Some(-5), ..Default::default() };
        a.apply(path, &change).unwrap();
        let after = a.read(path).unwrap();
        assert_eq!((after.flags, after.modified, after.accessed), (READONLY, Some(1_000_000), Some(-5)));
        assert_eq!(fs::metadata(path).unwrap().mode() & 0o777 & WRITE_BITS, 0);
        a.apply(path, &before.restore(&change)).unwrap();
        let back = a.read(path).unwrap();
        assert_eq!((back.flags, back.modified, back.accessed), (0, before.modified, before.accessed));
    }

    #[test]
    fn files_and_folders_change_and_change_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f.txt");
        fs::write(&file, "x").unwrap();
        attrs_round_trip(&file);
        let folder = dir.path().join("sub");
        fs::create_dir(&folder).unwrap();
        attrs_round_trip(&folder);
    }

    #[test]
    fn hidden_and_created_are_unsupported_and_change_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let before = UnixAttributes.read(dir.path()).unwrap();
        for change in [
            AttrChange { set: HIDDEN | READONLY, ..Default::default() },
            AttrChange { created: Some(1), modified: Some(2), ..Default::default() },
        ] {
            let e = UnixAttributes.apply(dir.path(), &change).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::Unsupported);
        }
        assert_eq!(UnixAttributes.read(dir.path()).unwrap(), before);
    }

    #[test]
    fn a_missing_item_fails() {
        let change = AttrChange { set: READONLY, ..Default::default() };
        assert!(UnixAttributes.apply(Path::new("/nonexistent/filemar"), &change).is_err());
    }

    #[test]
    fn trash_ids_round_trip() {
        for id in [OsString::from("/home/u/.local/share/Trash/info/a.trashinfo"), OsString::from_vec(vec![b'/', 0xfe])]
        {
            assert_eq!(trash_id_from_text(&trash_id_text(&id)), Some(id));
        }
    }
}
