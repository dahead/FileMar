//! What lies around a local folder, for views that show more of a folder than its items: where its links lead
//! ([`LinkTargets`]), the folder that comes after it among its parent's folders ([`next_folder_beside`]), and what a
//! name inside it marks the folder as ([`FolderMarker`]). The first two read the disk: worker threads only.

use super::{Attr, DirReader, Hidden, natural_cmp};
use crate::path::LocalPath;
use std::ffi::OsStr;
use std::path::PathBuf;

/// Where a link in a folder leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkLeads {
    /// Its target does not exist (or cannot be reached).
    Nowhere,
    /// To the folder itself or to one above it: following it never ends.
    Up,
    Elsewhere,
}

/// Resolves the links of one folder; the folder's own real path is worked out once.
pub struct LinkTargets<'a> {
    folder: &'a LocalPath,
    real: Option<PathBuf>,
}

impl<'a> LinkTargets<'a> {
    pub fn of(folder: &'a LocalPath) -> Self {
        LinkTargets { folder, real: std::fs::canonicalize(folder).ok() }
    }

    /// Where the link `name` of the folder leads.
    pub fn leads(&self, name: &OsStr) -> LinkLeads {
        match std::fs::canonicalize(self.folder.join(name)) {
            Err(_) => LinkLeads::Nowhere,
            Ok(target) if self.real.as_ref().is_some_and(|real| real.starts_with(&target)) => LinkLeads::Up,
            Ok(_) => LinkLeads::Elsewhere,
        }
    }
}

/// The folder after `folder` among its parent's folders, in the natural order of their names without regard to
/// case (hidden ones only when `hidden` shows them).
pub fn next_folder_beside(folder: &LocalPath, reader: &dyn DirReader, hidden: Hidden) -> Option<LocalPath> {
    let (parent, own) = (folder.folder()?, folder.file_name()?.to_string_lossy().to_lowercase());
    let mut next: Option<(String, LocalPath)> = None;
    let _ = reader.read_dir(&parent, &mut |name, meta| {
        if !meta.kind.is_folder() || !hidden.shows(meta.attrs.has(Attr::Hidden)) {
            return;
        }
        let lower = name.to_string_lossy().to_lowercase();
        let after_own = natural_cmp(&lower, &own).is_gt();
        if after_own && next.as_ref().is_none_or(|(best, _)| natural_cmp(&lower, best).is_lt()) {
            next = Some((lower, parent.join(name)));
        }
    });
    next.map(|(_, path)| path)
}

/// What an entry of a folder marks the folder as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FolderMarker {
    /// A version-controlled working copy (it holds `.git`).
    Repository,
}

impl FolderMarker {
    /// What an entry named `name` marks its folder as.
    pub fn of_name(name: &str) -> Option<FolderMarker> {
        (name == ".git").then_some(FolderMarker::Repository)
    }
}
