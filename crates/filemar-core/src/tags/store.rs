//! The store port: an item's tags as the platform keeps them in the item, and one function applying a
//! [`TagChange`] to items through it.

use super::item::{ItemTags, TagChange};
use filemar_fs::path::LocalPath;
use std::fmt;
use std::io;

/// Name of the extended attribute (Linux) and of the alternate data stream (Windows) holding an item's tags.
pub const ATTRIBUTE: &str = "user.xdg.tags";

/// Reads and writes an item's stored tags (the platform: Linux extended attribute, Windows alternate data stream),
/// converting the stored value with [`ItemTags::parse`] and [`ItemTags::stored`]. A file system that cannot hold
/// them fails with [`unsupported`]'s error.
pub trait TagStore: Send + Sync {
    /// The item's tags; empty when it carries none.
    fn read(&self, path: &LocalPath) -> io::Result<ItemTags>;
    /// Stores `tags`; empty tags remove the stored value.
    fn write(&self, path: &LocalPath, tags: &ItemTags) -> io::Result<()>;
}

/// The file system cannot hold tags: the error inside the `io::Error` of [`unsupported`].
#[derive(Debug)]
pub struct TagsUnsupported;

impl fmt::Display for TagsUnsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(filemar_i18n::t("tags.not_supported"))
    }
}

impl std::error::Error for TagsUnsupported {}

/// The error of a file system that cannot hold tags (`ErrorKind::Unsupported`).
pub fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, TagsUnsupported)
}

/// An item whose tags a change rewrote.
#[derive(Clone, Debug)]
pub struct Retagged {
    pub path: LocalPath,
    pub before: ItemTags,
    pub after: ItemTags,
}

/// What applying a change to items did: the items it changed, and the items it could not read or write.
#[derive(Debug, Default)]
pub struct TagWriteResult {
    pub changed: Vec<Retagged>,
    pub failed: Vec<(LocalPath, io::Error)>,
}

/// Applies `change` to each of `paths` through `store` (blocking: on a worker); items it leaves as they are are
/// not written.
pub fn write_change(
    store: &dyn TagStore,
    paths: impl IntoIterator<Item = LocalPath>,
    change: &TagChange,
) -> TagWriteResult {
    let mut result = TagWriteResult::default();
    for path in paths {
        let written = store.read(&path).and_then(|before| {
            let after = before.changed(change);
            if after != before {
                store.write(&path, &after)?;
            }
            Ok((before, after))
        });
        match written {
            Ok((before, after)) if before != after => result.changed.push(Retagged { path, before, after }),
            Ok(_) => {}
            Err(e) => result.failed.push((path, e)),
        }
    }
    result
}
