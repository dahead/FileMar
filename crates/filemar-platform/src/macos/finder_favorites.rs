//! The folders the Finder's sidebar lists as favorites, for "Import from the system" in Settings → Favorites. macOS
//! keeps them in a shared file list: an archive of a table whose `items` name each folder by a bookmark. There is no
//! public interface to it, and macOS lets only programs with full disk access read it.

use super::plist::Plist;
use crate::PlatformError;
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSData, NSURL, NSURLBookmarkResolutionOptions};
use std::io;
use std::path::PathBuf;

/// The list in the home folder, without its extension.
const LIST: &str = "Library/Application Support/com.apple.sharedfilelist/com.apple.LSSharedFileList.FavoriteItems";
/// The extensions of the list, the newest system's first: an update of macOS leaves the older file behind.
const EXTENSIONS: [&str; 3] = ["sfl4", "sfl3", "sfl2"];
/// The `visibility` of an entry the sidebar shows; one switched off in the Finder's settings has another.
const VISIBLE: u64 = 0;
/// The extension of the Finder's own searches ("Recents"), which are folders on the disk.
const CANNED_SEARCH: &str = "cannedSearch";

/// The favorite folders in the sidebar's order; none when the Finder has no list yet. Those on a volume that is not
/// there are left out. Blocking: call it from a worker.
pub(super) fn folders() -> io::Result<Vec<PathBuf>> {
    let Some(archive) = read_list()? else { return Ok(Vec::new()) };
    let list = Plist::unarchive(&archive).ok_or(PlatformError::FinderFavoritesUnreadable)?;
    let items = list.get("items").ok_or(PlatformError::FinderFavoritesUnreadable)?.items();
    Ok(items.iter().filter(|item| is_shown(item)).filter_map(folder).collect())
}

/// The newest list there is.
fn read_list() -> io::Result<Option<Vec<u8>>> {
    let Some(home) = dirs::home_dir() else { return Ok(None) };
    for extension in EXTENSIONS {
        match std::fs::read(home.join(format!("{LIST}.{extension}"))) {
            Ok(archive) => return Ok(Some(archive)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

fn is_shown(item: &Plist) -> bool {
    item.get("visibility").and_then(Plist::number).is_none_or(|visibility| visibility == VISIBLE)
}

/// The folder `item` stands for; `None` for what is no folder (AirDrop, "Recents").
fn folder(item: &Plist) -> Option<PathBuf> {
    let path = resolve(item.get("Bookmark")?.data()?)?;
    (path.is_dir() && path.extension().is_none_or(|ext| ext != CANNED_SEARCH)).then_some(path)
}

/// Where the item a bookmark names is now, without connecting to a server for it.
fn resolve(bookmark: &[u8]) -> Option<PathBuf> {
    autoreleasepool(|_| {
        let options = NSURLBookmarkResolutionOptions::WithoutUI | NSURLBookmarkResolutionOptions::WithoutMounting;
        // SAFETY: a null pointer is allowed (whether the bookmark is out of date is not asked for).
        let url = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                &NSData::with_bytes(bookmark),
                options,
                None,
                std::ptr::null_mut(),
            )
        };
        url.ok().filter(|url| url.isFileURL())?.to_file_path()
    })
}
