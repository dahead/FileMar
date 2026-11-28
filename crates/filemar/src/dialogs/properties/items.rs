//! The items of a properties dialog and what the first worker read about them all.

use filemar_fs::listing::ItemMeta;
use filemar_fs::usage::FolderSize;
use filemar_platform::DiskSpace;
use std::path::{Path, PathBuf};

pub(super) struct Items {
    paths: Vec<PathBuf>,
    /// The items are drives (This PC, the navigation pane's drives): capacity and free space instead of a count.
    volumes: bool,
    metas: Option<Vec<Option<ItemMeta>>>,
    /// Totals of the summary page (several items).
    total: Option<(FolderSize, bool)>,
    total_space: Option<DiskSpace>,
}

impl Items {
    /// `paths` (at least one); `volumes`: they are drives.
    pub(super) fn new(paths: Vec<PathBuf>, volumes: bool) -> Self {
        Items { paths, volumes, metas: None, total: None, total_space: None }
    }

    /// Every item's metadata (`None`: the item does not exist).
    pub(super) fn set_metas(&mut self, metas: Vec<Option<ItemMeta>>) {
        self.metas = Some(metas);
    }

    /// Running (`done` false) or final totals of the folders' contents.
    pub(super) fn set_total(&mut self, size: FolderSize, done: bool) {
        self.total = Some((size, done));
    }

    /// Capacity and free space of the drives together.
    pub(super) fn set_total_space(&mut self, space: DiskSpace) {
        self.total_space = Some(space);
    }

    pub(super) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub(super) fn path(&self, index: usize) -> &Path {
        &self.paths[index]
    }

    pub(super) fn len(&self) -> usize {
        self.paths.len()
    }

    pub(super) fn volumes(&self) -> bool {
        self.volumes
    }

    /// Several items: the summary and one page per item.
    pub(super) fn paged(&self) -> bool {
        self.paths.len() > 1
    }

    pub(super) fn metas(&self) -> Option<&[Option<ItemMeta>]> {
        self.metas.as_deref()
    }

    /// The metadata of item `index`, once read.
    pub(super) fn meta(&self, index: usize) -> Option<ItemMeta> {
        self.metas.as_ref().and_then(|m| m.get(index).copied().flatten())
    }

    pub(super) fn total(&self) -> Option<(FolderSize, bool)> {
        self.total
    }

    pub(super) fn total_space(&self) -> Option<DiskSpace> {
        self.total_space
    }
}
