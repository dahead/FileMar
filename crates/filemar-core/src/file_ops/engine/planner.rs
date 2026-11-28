//! Where a source may go: never into itself, and into its own folder only as a copy. By the paths' text, and on
//! this computer also by the identities of the target folder and the folders above it (a link that leads back into
//! the source), read once per target folder.

use super::pair::Pair;
use crate::vfs::{Entry, FileIdentity, LocalFs};
use std::path::{Path, PathBuf};

/// The identities of a target folder and of the folders above it.
struct FolderIds {
    folder: PathBuf,
    own: Option<FileIdentity>,
    chain: Vec<FileIdentity>,
}

#[derive(Default)]
pub(super) struct Planner {
    /// Of the target folder asked about last (this computer only).
    folder_ids: Option<FolderIds>,
}

impl Planner {
    /// The identities of `folder` and its parents, read once per target folder.
    fn folder_ids(&mut self, local: &LocalFs, folder: &Path) -> &FolderIds {
        if self.folder_ids.as_ref().is_none_or(|ids| ids.folder != folder) {
            let (own, chain) = (local.identity(folder), local.ancestor_ids(folder));
            self.folder_ids = Some(FolderIds { folder: folder.to_path_buf(), own, chain });
        }
        self.folder_ids.as_ref().expect("set above")
    }

    /// The folder `src` would be copied into `folder` inside itself: by the path's text, or (this computer)
    /// because `folder` leads into `src` through a link.
    pub(super) fn inside_itself(&mut self, pair: Pair<'_>, src: &Path, meta: &Entry, folder: &Path) -> bool {
        if !meta.is_dir() || !pair.same() {
            return false;
        }
        if pair.dst.is_under(folder, src) {
            return true;
        }
        let Some(local) = pair.local() else { return false };
        local.identity(src).is_some_and(|id| self.folder_ids(local, folder).chain.contains(&id))
    }

    /// `target` is the folder `src` lies in, by the path's text or (this computer) reached through a link.
    pub(super) fn same_folder(&mut self, pair: Pair<'_>, src: &Path, target: &Path) -> bool {
        let Some(parent) = pair.src.parent(src).filter(|_| pair.same()) else { return false };
        if pair.dst.same_path(parent, target) {
            return true;
        }
        let Some(local) = pair.local() else { return false };
        let own = self.folder_ids(local, target).own;
        own.is_some() && local.identity(parent) == own
    }
}
