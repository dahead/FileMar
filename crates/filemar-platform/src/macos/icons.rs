//! The Finder's icons and type names, from `NSWorkspace` and the system's uniform types.

use super::pixels;
use crate::types::{Image, PlaceIcon};
use filemar_fs::listing::{Ext, FileType, ItemKind};
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSImage, NSImageNameComputer, NSImageNameNetwork, NSImageNameTrashEmpty, NSWorkspace};
use objc2_foundation::NSString;
use objc2_uniform_type_identifiers::{UTType, UTTypeData, UTTypeFolder, UTTypeVolume};
use std::path::Path;

/// The extension of an application's folder.
const APP: &str = "app";

/// The system's type of files with the extension `ext`; the plain file's for none and for unknown ones.
pub(super) fn content_type(ext: Option<&Ext>) -> Retained<UTType> {
    // SAFETY: a constant of the framework.
    ext.and_then(|ext| UTType::typeWithFilenameExtension(&NSString::from_str(ext.as_str())))
        .unwrap_or_else(|| unsafe { UTTypeData }.into())
}

fn uniform_type(ty: &FileType) -> Retained<UTType> {
    match ty {
        // SAFETY: a constant of the framework.
        FileType::Folder => unsafe { UTTypeFolder }.into(),
        FileType::File(ext) => content_type(ext.as_ref()),
    }
}

pub(super) fn type_icon(ty: &FileType, size: u32) -> Option<Image> {
    autoreleasepool(|_| of_type(&uniform_type(ty), size))
}

fn of_type(ty: &UTType, size: u32) -> Option<Image> {
    pixels::icon(&NSWorkspace::sharedWorkspace().iconForContentType(ty), size)
}

pub(super) fn type_name(ty: &FileType) -> Option<String> {
    autoreleasepool(|_| Some(uniform_type(ty).localizedDescription()?.to_string()))
}

/// Applications show their own icon.
pub(super) fn has_own(ext: Option<&Ext>, kind: ItemKind) -> bool {
    kind.is_folder() && ext.is_some_and(|ext| ext.as_str() == APP)
}

/// The icon the Finder shows for the item at `path`.
pub(super) fn item_icon(path: &Path, size: u32) -> Option<Image> {
    let path = path.to_str()?;
    autoreleasepool(|_| pixels::icon(&NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path)), size))
}

/// The icon of the application the program at the path `program` belongs to; `None` for a command-line program.
pub(super) fn program_icon(program: &str, size: u32) -> Option<Image> {
    let path = Path::new(program);
    let app = path.ancestors().find(|folder| folder.extension().is_some_and(|ext| ext == APP))?;
    app.is_dir().then(|| item_icon(app, size))?
}

/// The icon of a place. Drives that may sleep or be empty are not asked for theirs: they get the common one.
pub(super) fn place_icon(place: PlaceIcon, path: &Path, size: u32) -> Option<Image> {
    if place.own_glyph() {
        return None;
    }
    // SAFETY: constants of the frameworks.
    let (computer, trash, network, volume) =
        unsafe { (NSImageNameComputer, NSImageNameTrashEmpty, NSImageNameNetwork, UTTypeVolume) };
    match place {
        PlaceIcon::ThisPc => named(computer, size),
        PlaceIcon::Trash => named(trash, size),
        PlaceIcon::NetworkDrive | PlaceIcon::NetworkDriveOff => named(network, size),
        PlaceIcon::RemovableDrive | PlaceIcon::OpticalDrive => autoreleasepool(|_| of_type(volume, size)),
        PlaceIcon::Home
        | PlaceIcon::Desktop
        | PlaceIcon::Documents
        | PlaceIcon::Downloads
        | PlaceIcon::Pictures
        | PlaceIcon::Music
        | PlaceIcon::Videos
        | PlaceIcon::Cloud(_)
        | PlaceIcon::SyncPair
        | PlaceIcon::FixedDrive => item_icon(path, size),
    }
}

fn named(name: &NSString, size: u32) -> Option<Image> {
    autoreleasepool(|_| pixels::icon(&*NSImage::imageNamed(name)?, size))
}
