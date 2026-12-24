//! Tags on macOS: none yet. The Finder keeps its tags in a format of its own, and filemar writes no second one next to
//! it.

use filemar_core::tags::{ItemTags, TagStore, unsupported};
use filemar_fs::path::LocalPath;
use std::io;

pub(super) struct NoTags;

impl TagStore for NoTags {
    fn read(&self, _path: &LocalPath) -> io::Result<ItemTags> {
        Ok(ItemTags::default())
    }

    fn write(&self, _path: &LocalPath, _tags: &ItemTags) -> io::Result<()> {
        Err(unsupported())
    }
}
