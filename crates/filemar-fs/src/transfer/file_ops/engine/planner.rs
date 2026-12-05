//! Where a source may go on this computer beyond the paths' text: a link that leads from the target folder back into
//! the source, a target folder reached through a link that is the source's own folder. By the identities of the
//! target folder and of the folders above it, read once per target folder.

use crate::path::LocalPath;
use crate::vfs::{FileIdentity, LocalFs};

/// The identities of a target folder and of the folders above it.
struct FolderIds {
    folder: LocalPath,
    own: Option<FileIdentity>,
    chain: Vec<FileIdentity>,
}

#[derive(Default)]
pub(super) struct Planner {
    /// Of the target folder asked about last.
    folder_ids: Option<FolderIds>,
}

impl Planner {
    /// The identities of `folder` and its parents, read once per target folder.
    fn folder_ids(&mut self, local: &LocalFs, folder: &LocalPath) -> &FolderIds {
        if self.folder_ids.as_ref().is_none_or(|ids| ids.folder != *folder) {
            let (own, chain) = (local.identity(folder), local.ancestor_ids(folder));
            self.folder_ids = Some(FolderIds { folder: folder.clone(), own, chain });
        }
        self.folder_ids.as_ref().expect("set above")
    }

    /// `folder` leads into `src` through a link: `src` is the folder or one of the folders above it.
    pub(super) fn leads_into(&mut self, local: &LocalFs, folder: &LocalPath, src: &LocalPath) -> bool {
        local.identity(src).is_some_and(|id| self.folder_ids(local, folder).chain.contains(&id))
    }

    /// `target` is the folder `parent`, reached through a link.
    pub(super) fn is_folder(&mut self, local: &LocalFs, target: &LocalPath, parent: &LocalPath) -> bool {
        let own = self.folder_ids(local, target).own;
        own.is_some() && local.identity(parent) == own
    }
}
