//! File tags as the extended attribute `user.xdg.tags` (freedesktop convention, shared with Dolphin / Baloo and
//! other tools). Symbolic links are followed: Linux allows no `user.` attributes on links themselves.

use filemar_core::tags::{ATTRIBUTE, TagStore, unsupported};
use rustix::fs::XattrFlags;
use rustix::io::Errno;
use std::io;
use std::path::Path;

/// Room for the usual value; a longer one is read again into room for the largest value Linux allows.
const SMALL: usize = 512;
const XATTR_SIZE_MAX: usize = 65536;

pub(crate) struct XattrTags;

impl TagStore for XattrTags {
    fn read(&self, path: &Path) -> io::Result<Option<String>> {
        let mut small = [0u8; SMALL];
        match rustix::fs::getxattr(path, ATTRIBUTE, &mut small[..]) {
            Ok(n) => Ok(text(&small[..n])),
            Err(Errno::RANGE) => {
                let mut big = vec![0u8; XATTR_SIZE_MAX];
                let n = rustix::fs::getxattr(path, ATTRIBUTE, &mut big[..])?;
                Ok(text(&big[..n]))
            }
            // No tags, or a file system without attributes: nothing to show.
            Err(Errno::NODATA | Errno::NOTSUP) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn write(&self, path: &Path, value: Option<&str>) -> io::Result<()> {
        let result = match value.filter(|v| !v.is_empty()) {
            Some(v) => rustix::fs::setxattr(path, ATTRIBUTE, v.as_bytes(), XattrFlags::empty()),
            None => match rustix::fs::removexattr(path, ATTRIBUTE) {
                Err(Errno::NODATA) => Ok(()),
                other => other,
            },
        };
        match result {
            Ok(()) => Ok(()),
            Err(Errno::NOTSUP) => Err(unsupported()),
            Err(e) => Err(e.into()),
        }
    }
}

fn text(bytes: &[u8]) -> Option<String> {
    let s = String::from_utf8_lossy(bytes);
    let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!s.is_empty()).then(|| s.to_owned())
}
