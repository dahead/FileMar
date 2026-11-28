//! How the system writes places: which names are drives, shares and roots (the platform's rules, a portable default).

use std::path::Path;

/// What reading a place's kind needs to know beyond its text, which core does not find out itself (no I/O, no
/// platform code): the folders named like an archive that are real folders, and how the system writes share lists.
pub trait PlaceRules {
    /// The folder named like an archive (`backup.zip/`) was found to be a real folder by a folder reader (the app
    /// keeps what its readers learned).
    fn is_real_folder(&self, _path: &Path) -> bool {
        false
    }

    /// `//server` names a server's share list as `\\server` does (Windows); elsewhere it is a folder (`//usr` is
    /// `/usr`).
    fn slash_share_lists(&self) -> bool;
}

/// The rules without learned folders: every name like an archive is taken as an archive.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub slash_share_lists: bool,
}

impl PlaceRules for Rules {
    fn slash_share_lists(&self) -> bool {
        self.slash_share_lists
    }
}
