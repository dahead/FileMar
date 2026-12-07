//! Renaming one item, the same for the list's rename field and the navigation pane's. Runs on a worker.

use filemar_fs::path::{FileName, ItemPath};
use filemar_fs::rename::RenameError;

/// What a rename of one item changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RenameKind {
    /// Only the letter case, on a file system that ignores it.
    CaseOnly,
    Full,
}

impl RenameKind {
    /// The kind of renaming `old` to `new` on this computer's file systems.
    pub(crate) fn of(old: &str, new: &FileName) -> RenameKind {
        if filemar_platform::current().path_case().eq(new.as_str(), old) {
            RenameKind::CaseOnly
        } else {
            RenameKind::Full
        }
    }
}

/// Renames `item` to `new`: on this computer in its folder, on a server through its connection.
pub(crate) fn rename_item(item: &ItemPath, new: &FileName, kind: RenameKind) -> Result<(), RenameError> {
    let old = item.file_name().unwrap_or_default().to_owned();
    match item {
        ItemPath::Local(path) => {
            let Some(folder) = path.folder() else {
                let source = std::io::Error::from(std::io::ErrorKind::InvalidInput);
                return Err(RenameError::Failed { old, source });
            };
            filemar_fs::rename::rename_one(&folder, &old, new, kind == RenameKind::CaseOnly)
        }
        ItemPath::Remote(at) => {
            filemar_fs::server::rename(filemar_remote::hub(), &at.to_path(), new.as_str()).map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    RenameError::Exists { new: new.clone() }
                } else {
                    RenameError::Failed { old, source: e }
                }
            })
        }
    }
}
