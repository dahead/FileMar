//! The tags stored in a file or folder itself, so they travel with renames, moves and copies: on Linux the extended
//! attribute `user.xdg.tags` (the freedesktop convention, comma-separated, shared with other tools such as Dolphin),
//! on Windows an NTFS alternate data stream of that name. File systems without either (FAT, exFAT, some network
//! shares) cannot hold tags: writing fails with an error [`unsupported`] recognizes.

use std::io;
use std::path::Path;

/// The attribute (Linux) and stream (Windows) name.
pub const NAME: &str = "user.xdg.tags";

/// The tags of an attribute value: comma-separated, trimmed, empty ones and repeats left out.
pub fn parse(value: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in value.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        if !tags.iter().any(|t| t == tag) {
            tags.push(tag.to_owned());
        }
    }
    tags
}

/// The attribute value of `tags`.
pub fn format(tags: &[String]) -> String {
    tags.join(",")
}

/// The tags of `path`; empty when it has none (or its file system cannot hold any).
pub fn read(path: &Path) -> io::Result<Vec<String>> {
    match imp::read(path) {
        Ok(Some(value)) => Ok(parse(&String::from_utf8_lossy(&value))),
        Ok(None) => Ok(Vec::new()),
        Err(e) if unsupported(&e) => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Stores `tags` in `path` (none: removes the attribute).
pub fn write(path: &Path, tags: &[String]) -> io::Result<()> {
    if tags.is_empty() { imp::remove(path) } else { imp::write(path, format(tags).as_bytes()) }
}

/// Whether `e` says the file system cannot hold tags.
pub fn unsupported(e: &io::Error) -> bool {
    imp::unsupported(e)
}

#[cfg(unix)]
mod imp {
    use super::NAME;
    use std::ffi::CString;
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    fn c_path(path: &Path) -> io::Result<CString> {
        CString::new(path.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
    }

    fn c_name() -> CString {
        CString::new(NAME).unwrap_or_default()
    }

    pub fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
        let (path, name) = (c_path(path)?, c_name());
        let mut buf = vec![0u8; 256];
        loop {
            // SAFETY: both strings are NUL-terminated; `buf` has `buf.len()` writable bytes.
            let n = unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
            if n >= 0 {
                buf.truncate(n as usize);
                return Ok(Some(buf));
            }
            let e = io::Error::last_os_error();
            match e.raw_os_error() {
                Some(libc::ENODATA) => return Ok(None),
                Some(libc::ERANGE) if buf.len() < 1 << 16 => buf.resize(buf.len() * 4, 0),
                _ => return Err(e),
            }
        }
    }

    pub fn write(path: &Path, value: &[u8]) -> io::Result<()> {
        let (path, name) = (c_path(path)?, c_name());
        // SAFETY: both strings are NUL-terminated; `value` is readable for its length.
        let r = unsafe { libc::setxattr(path.as_ptr(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0) };
        if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    pub fn remove(path: &Path) -> io::Result<()> {
        let (path, name) = (c_path(path)?, c_name());
        // SAFETY: both strings are NUL-terminated.
        let r = unsafe { libc::removexattr(path.as_ptr(), name.as_ptr()) };
        match r {
            0 => Ok(()),
            _ => {
                let e = io::Error::last_os_error();
                if e.raw_os_error() == Some(libc::ENODATA) { Ok(()) } else { Err(e) }
            }
        }
    }

    pub fn unsupported(e: &io::Error) -> bool {
        // Extended attributes are off, or `user.*` attributes are not allowed on this kind of file.
        matches!(e.raw_os_error(), Some(libc::ENOTSUP) | Some(libc::EPERM))
    }
}

#[cfg(windows)]
mod imp {
    use super::NAME;
    use std::io;
    use std::path::{Path, PathBuf};

    /// `path:user.xdg.tags`.
    fn stream(path: &Path) -> PathBuf {
        let mut s = path.as_os_str().to_owned();
        s.push(":");
        s.push(NAME);
        PathBuf::from(s)
    }

    pub fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(stream(path)) {
            Ok(value) => Ok(Some(value)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn write(path: &Path, value: &[u8]) -> io::Result<()> {
        keep_modified(path, || std::fs::write(stream(path), value))
    }

    pub fn remove(path: &Path) -> io::Result<()> {
        keep_modified(path, || match std::fs::remove_file(stream(path)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        })
    }

    /// Runs `change` and puts the item's modification time back (writing a stream changes it).
    fn keep_modified(path: &Path, change: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        let before = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        change()?;
        if let Some(time) = before {
            // std opens folders too (it asks for backup semantics).
            let _ = std::fs::OpenOptions::new().write(true).open(path).and_then(|f| f.set_modified(time));
        }
        Ok(())
    }

    pub fn unsupported(e: &io::Error) -> bool {
        // ERROR_INVALID_NAME / ERROR_INVALID_PARAMETER / ERROR_NOT_SUPPORTED: no streams on this file system.
        matches!(e.raw_os_error(), Some(123) | Some(87) | Some(50))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_split_at_commas_without_blanks_or_repeats() {
        assert_eq!(parse(" Red,, Work ,Red,"), ["Red", "Work"]);
    }

    #[test]
    fn tags_round_trip_through_the_value() {
        let tags = vec!["Red".to_owned(), "Two words".to_owned()];
        assert_eq!(parse(&format(&tags)), tags);
    }

    #[test]
    fn tags_are_stored_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let tags = vec!["Red".to_owned()];
        match write(&file, &tags) {
            // The test machine's temporary folder may not hold extended attributes.
            Err(e) if unsupported(&e) => {}
            other => {
                other.unwrap();
                assert_eq!(read(&file).unwrap(), tags);
                write(&file, &[]).unwrap();
                assert!(read(&file).unwrap().is_empty());
            }
        }
    }
}
