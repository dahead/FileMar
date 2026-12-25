//! The Finder's aliases: files that name another item by a bookmark, which finds it also after it was moved. The file
//! system does not follow them as it does symbolic links.

use super::file_url;
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSURL, NSURLBookmarkResolutionOptions, NSURLIsAliasFileKey, NSURLIsPackageKey};
use std::path::{Path, PathBuf};

/// What the alias at `path` names; `None` for any other file, for an alias whose item cannot be reached without asking
/// the user (the system does that when it opens the alias), and for one to a package: an application is a folder on
/// the disk, but opening it starts it.
///
/// Blocking: a volume the item lies on is mounted for it.
pub(super) fn target(path: &Path) -> Option<PathBuf> {
    autoreleasepool(|_| {
        let alias = file_url::of(path).ok()?;
        // SAFETY: constants of the framework.
        let (is_alias, is_package) = unsafe { (NSURLIsAliasFileKey, NSURLIsPackageKey) };
        if file_url::flag(&alias, is_alias) != Some(true) {
            return None;
        }
        let options = NSURLBookmarkResolutionOptions::WithoutUI;
        let target = NSURL::URLByResolvingAliasFileAtURL_options_error(&alias, options).ok()?;
        if file_url::flag(&target, is_package) == Some(true) {
            return None;
        }
        target.to_file_path()
    })
}
