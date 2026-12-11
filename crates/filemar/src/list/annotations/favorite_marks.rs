//! The favorites as the list tells its items from them (`FavoriteMarks`), taken from the settings once per change:
//! each favorite with the name its folder lists it under, so an item is compared as a whole only when a favorite
//! has its name.

use filemar_core::navigation::{FavoriteList, FavoriteTarget};
use std::ffi::{OsStr, OsString};

/// One favorite and the name its folder lists it under (`None`: it has none, a drive's root or a virtual place).
struct Named {
    name: Option<OsString>,
    target: FavoriteTarget,
}

#[derive(Default)]
pub(in crate::list) struct FavoriteMarks {
    /// The settings' version the favorites were taken from.
    settings_version: Option<u64>,
    named: Vec<Named>,
}

impl FavoriteMarks {
    /// Takes `favorites` again when the settings changed since they were taken (`version`).
    pub(in crate::list) fn sync(&mut self, version: u64, favorites: &FavoriteList) {
        if self.settings_version == Some(version) {
            return;
        }
        self.settings_version = Some(version);
        self.named = favorites
            .iter()
            .map(|f| Named { name: f.target().name().map(OsStr::to_os_string), target: f.target().clone() })
            .collect();
    }

    /// Whether the item listed as `name` is a favorite. `target` says what the item is as a favorite; it is
    /// asked only when a favorite has that name (building it needs the item's path).
    pub(in crate::list) fn marks(&self, name: &OsStr, target: impl FnOnce() -> Option<FavoriteTarget>) -> bool {
        let case = filemar_platform::current().path_case();
        if !self.named.iter().any(|f| f.name.as_deref().is_none_or(|n| case.os_eq(n, name))) {
            return false;
        }
        target().is_some_and(|target| self.named.iter().any(|f| f.target.same(&target, case)))
    }
}
