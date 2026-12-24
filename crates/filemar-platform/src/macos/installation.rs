//! How filemar is installed on macOS: as `filemar.app`, which an update replaces as a whole.

use filemar_core::update::{Installation, NoSelfUpdate};
use std::path::Path;

/// The folder macOS runs a downloaded app from until the user has moved it with the Finder: a read-only copy under
/// a path that is new at every start ("app translocation").
const TRANSLOCATION: &str = "AppTranslocation";

pub(super) fn installation() -> Result<Installation, NoSelfUpdate> {
    // Resolved: started through a link (from a folder in `PATH`), macOS names the link.
    let exe = std::env::current_exe().and_then(|exe| exe.canonicalize()).map_err(|_| NoSelfUpdate::UnknownPlace)?;
    if is_translocated(&exe) {
        return Err(NoSelfUpdate::TemporaryCopy);
    }
    Installation::app_of(&exe).ok_or(NoSelfUpdate::OutsideApp)
}

fn is_translocated(exe: &Path) -> bool {
    exe.components().any(|part| part.as_os_str() == TRANSLOCATION)
}
