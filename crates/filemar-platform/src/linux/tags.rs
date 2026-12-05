//! File tags as the extended attribute `user.xdg.tags` (freedesktop convention, shared with Dolphin / Baloo and
//! other tools). Symbolic links are followed: Linux allows no `user.` attributes on links themselves.

use filemar_core::tags::{ATTRIBUTE, ItemTags, TagStore, unsupported};
use filemar_fs::path::LocalPath;
use rustix::fs::XattrFlags;
use rustix::io::Errno;
use std::io;

/// Room for the usual value; a longer one is read again into room for the largest value Linux allows.
const SMALL: usize = 512;
const XATTR_SIZE_MAX: usize = 65536;

pub(crate) struct XattrTags;

impl TagStore for XattrTags {
    fn read(&self, path: &LocalPath) -> io::Result<ItemTags> {
        let mut small = [0u8; SMALL];
        match rustix::fs::getxattr(path.as_path(), ATTRIBUTE, &mut small[..]) {
            Ok(n) => Ok(text(&small[..n])),
            Err(Errno::RANGE) => {
                let mut big = vec![0u8; XATTR_SIZE_MAX];
                let n = rustix::fs::getxattr(path.as_path(), ATTRIBUTE, &mut big[..])?;
                Ok(text(&big[..n]))
            }
            // No tags, or a file system without attributes: nothing to show.
            Err(Errno::NODATA | Errno::NOTSUP) => Ok(ItemTags::default()),
            Err(e) => Err(e.into()),
        }
    }

    fn write(&self, path: &LocalPath, tags: &ItemTags) -> io::Result<()> {
        let result = match tags.stored() {
            Some(v) => rustix::fs::setxattr(path.as_path(), ATTRIBUTE, v.as_bytes(), XattrFlags::empty()),
            None => match rustix::fs::removexattr(path.as_path(), ATTRIBUTE) {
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

/// The tags of a stored value (UTF-8, maybe ending in NUL).
fn text(bytes: &[u8]) -> ItemTags {
    ItemTags::parse(String::from_utf8_lossy(bytes).trim_matches('\0'))
}
