//! Renaming one item, the same for the list's rename field and the navigation pane's. Runs on a worker.

use filemar_core::rename::RenameError;
use std::path::Path;

/// Renames `original` in `folder` (its full path `from`) to `new`; `on_server`: the folder is on a server, reached
/// through its connection. `case_only`: only the case of letters changes.
pub fn rename_item(
    folder: &Path,
    from: &Path,
    original: &str,
    new: &str,
    case_only: bool,
    on_server: bool,
) -> Result<(), RenameError> {
    if !on_server {
        return filemar_core::rename::rename_one(folder, original, new, case_only);
    }
    filemar_core::remote::items::rename(filemar_remote::hub(), from, new).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            RenameError::Exists { new: new.to_owned() }
        } else {
            RenameError::Failed { old: original.to_owned(), source: e }
        }
    })
}
