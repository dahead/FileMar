//! Moving items to the system's trash through the `trash` crate, which hides the differences between the systems.
//! Listing and restoring what lies there is not part of it, as the crate can do that on some systems only.

use filemar_fs::transfer::{OpCause, OpError};
use std::path::PathBuf;

/// Moves `paths` to the trash the way `context` says; an error for every path that could not be moved.
pub(crate) fn delete(context: &trash::TrashContext, paths: &[PathBuf]) -> Vec<OpError> {
    if paths.is_empty() || context.delete_all(paths).is_ok() {
        return Vec::new();
    }
    // The batch failed somewhere: retry one by one to learn which paths failed (the others may already be
    // in the trash; those are skipped because they no longer exist).
    paths
        .iter()
        .filter(|p| p.symlink_metadata().is_ok())
        .filter_map(|p| context.delete(p).err().map(|e| OpError::new(p.clone(), cause(&e))))
        .collect()
}

/// Why the trash crate failed, in the system's words where it has them.
pub(crate) fn cause(e: &trash::Error) -> OpCause {
    match e {
        trash::Error::Os { description, .. } => OpCause::Reported(description.clone()),
        trash::Error::RestoreCollision { path, .. } => OpCause::Collision(path.clone()),
        other => OpCause::Reported(other.to_string()),
    }
}
