//! Icons of places. Local drives, user folders and OneDrive / SharePoint folders get their own shell icon (the one
//! Explorer shows, a drive's label icon or a known folder's symbol included); This PC, the Recycle Bin and drives the
//! shell would have to wait for (network, removable, optical – a sleeping share or an empty DVD drive) get the
//! system's stock icon, so a worker never blocks on them.

use super::gdi::take_icon;
use super::icons::{from_image_lists, icon, init_shell_icons};
use super::util::{ensure_com, wide_shell};
use crate::{Image, PlaceIcon};
use std::path::Path;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Shell::{
    SHGFI_FLAGS, SHGSI_ICON, SHGSI_LARGEICON, SHGSI_SMALLICON, SHGSI_SYSICONINDEX, SHGetStockIconInfo, SHSTOCKICONID,
    SHSTOCKICONINFO, SIID_DESKTOPPC, SIID_DRIVECD, SIID_DRIVEFIXED, SIID_DRIVENET, SIID_DRIVENETDISABLED,
    SIID_DRIVEREMOVE, SIID_FOLDER, SIID_RECYCLER,
};

pub fn place_icon(place: PlaceIcon, path: &Path, size: u32) -> Option<Image> {
    if place.own_glyph() {
        return None;
    }
    ensure_com();
    let stock = stock_id(place);
    if place.per_path()
        && let Some(own) = icon(&wide_shell(path), FILE_FLAGS_AND_ATTRIBUTES(0), SHGFI_FLAGS(0), size)
    {
        return Some(own);
    }
    stock_icon(stock, size)
}

/// The stock icon of a place: the icon itself where the path is not asked, the fallback where it is.
fn stock_id(place: PlaceIcon) -> SHSTOCKICONID {
    match place {
        PlaceIcon::ThisPc => SIID_DESKTOPPC,
        PlaceIcon::Trash => SIID_RECYCLER,
        PlaceIcon::FixedDrive => SIID_DRIVEFIXED,
        PlaceIcon::RemovableDrive => SIID_DRIVEREMOVE,
        PlaceIcon::OpticalDrive => SIID_DRIVECD,
        PlaceIcon::NetworkDrive => SIID_DRIVENET,
        PlaceIcon::NetworkDriveOff => SIID_DRIVENETDISABLED,
        PlaceIcon::Home
        | PlaceIcon::Desktop
        | PlaceIcon::Documents
        | PlaceIcon::Downloads
        | PlaceIcon::Pictures
        | PlaceIcon::Music
        | PlaceIcon::Videos
        | PlaceIcon::Cloud(_) => SIID_FOLDER,
    }
}

/// 16 and 32 px directly, larger sizes from the system image lists (like the other shell icons).
fn stock_icon(id: SHSTOCKICONID, size: u32) -> Option<Image> {
    init_shell_icons();
    let mut info = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
    if size <= 32 {
        let small = if size <= 16 { SHGSI_SMALLICON } else { SHGSI_LARGEICON };
        unsafe { SHGetStockIconInfo(id, SHGSI_ICON | small, &mut info) }.ok()?;
        return take_icon(info.hIcon);
    }
    unsafe { SHGetStockIconInfo(id, SHGSI_SYSICONINDEX, &mut info) }.ok()?;
    from_image_lists(info.iSysImageIndex, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_have_icons_in_all_sizes() {
        let windows = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_default();
        let drive = windows.ancestors().last().map(Path::to_path_buf).unwrap_or_default();
        let places = [
            (PlaceIcon::ThisPc, Path::new("")),
            (PlaceIcon::Trash, Path::new("")),
            (PlaceIcon::FixedDrive, drive.as_path()),
            (PlaceIcon::OpticalDrive, Path::new("Q:\\")),
            (PlaceIcon::NetworkDriveOff, Path::new("Z:\\")),
            (PlaceIcon::Documents, Path::new("C:\\no such folder")),
        ];
        for (place, path) in places {
            for size in [16, 32, 48, 256] {
                let image = place_icon(place, path, size).unwrap_or_else(|| panic!("{place:?} {size}"));
                assert!(image.is_visible(), "{place:?} {size}");
            }
        }
    }
}
