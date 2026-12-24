//! File lists on the pasteboard, as the Finder writes and reads them: one item per file with its URL and, for text
//! fields, its path. The Finder knows no cut (it moves when pasting with Option), so a cut list carries a mark only
//! filemar reads.

use super::file_url;
use crate::PlatformError;
use crate::types::{ClipboardFiles, ClipboardIntent};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSPasteboard, NSPasteboardItem, NSPasteboardTypeFileURL, NSPasteboardTypeString, NSPasteboardWriting,
};
use objc2_foundation::{NSArray, NSString, NSURL};
use std::io;
use std::path::PathBuf;

/// The type of the mark on the first item of a cut list.
const CUT: &str = "io.github.dahead.filemar.cut";

/// Puts `paths` on the pasteboard; none empties it.
pub(super) fn set_files(paths: &[PathBuf], intent: ClipboardIntent) -> io::Result<()> {
    autoreleasepool(|_| {
        let mut items = Vec::with_capacity(paths.len());
        for path in paths {
            let url = file_url::of(path)?.absoluteString().ok_or(io::ErrorKind::InvalidInput)?;
            let item = NSPasteboardItem::new();
            // SAFETY: constants of the framework.
            let (as_url, as_text) = unsafe { (NSPasteboardTypeFileURL, NSPasteboardTypeString) };
            item.setString_forType(&url, as_url);
            item.setString_forType(&NSString::from_str(&path.to_string_lossy()), as_text);
            if items.is_empty() && intent == ClipboardIntent::Cut {
                item.setString_forType(&NSString::new(), &NSString::from_str(CUT));
            }
            items.push(ProtocolObject::<dyn NSPasteboardWriting>::from_retained(item));
        }
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        if items.is_empty() || pasteboard.writeObjects(&NSArray::from_retained_slice(&items)) {
            Ok(())
        } else {
            Err(PlatformError::ClipboardTaken.into())
        }
    })
}

/// The files on the pasteboard; `None` when it holds something else.
pub(super) fn files() -> Option<ClipboardFiles> {
    autoreleasepool(|_| {
        let items = NSPasteboard::generalPasteboard().pasteboardItems()?;
        let paths: Vec<PathBuf> = items.iter().filter_map(|item| path(&item)).collect();
        let mark = NSString::from_str(CUT);
        let cut = items.iter().any(|item| item.types().containsObject(&mark));
        let intent = if cut { ClipboardIntent::Cut } else { ClipboardIntent::Copy };
        (!paths.is_empty()).then_some(ClipboardFiles { paths, intent })
    })
}

fn path(item: &NSPasteboardItem) -> Option<PathBuf> {
    // SAFETY: a constant of the framework.
    let url: Retained<NSURL> = NSURL::URLWithString(&*item.stringForType(unsafe { NSPasteboardTypeFileURL })?)?;
    // The Finder may name a file by its number (`file:///.file/id=…`), which this turns into its path.
    url.filePathURL()?.to_file_path()
}
