//! Renaming one item, the same for the list's rename field and the navigation pane's. Runs on a worker.

use std::path::Path;

/// Renames `original` in `folder` (its full path `from`) to `new`; on a server through its connection. `case_only`:
/// only the case of letters changes. The error is the translated message for the status bar.
pub fn rename_item(folder: &Path, from: &Path, original: &str, new: &str, case_only: bool) -> Result<(), String> {
    if !filemar_core::remote::is_remote(from) {
        return filemar_core::rename::rename_one(folder, original, new, case_only);
    }
    filemar_core::remote::items::rename(filemar_remote::hub(), from, new).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            filemar_core::tf!("list.cannot_rename_already_exists", new)
        } else {
            filemar_core::tf!("list.cannot_rename", original, e)
        }
    })
}
