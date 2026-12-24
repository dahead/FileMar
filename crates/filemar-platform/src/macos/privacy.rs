//! macOS' privacy protection: which refusals come from it and not from an item's own permissions.

use crate::types::AccessGrant;
use rustix::io::Errno;
use std::io;

/// What the user can allow so that reading does not fail with `error` again. The protection answers "operation not
/// permitted"; an item's own permissions answer "permission denied", and there nothing can be allowed.
pub(super) fn missing_grant(error: &io::Error) -> Option<AccessGrant> {
    (error.raw_os_error() == Some(Errno::PERM.raw_os_error())).then_some(AccessGrant::FullDiskAccess)
}
