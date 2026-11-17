//! Shell icons, type names and thumbnails.

use super::gdi::{take_bitmap, take_icon};
use super::util::{ensure_com, from_wide_string, wide, wide_shell};
use crate::Image;
use filemar_core::listing::{ATTR_DIRECTORY, ATTR_READONLY, ATTR_SYSTEM};
use std::path::Path;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHFILEINFOW, SHGFI_FLAGS, SHGFI_ICON, SHGFI_LARGEICON,
    SHGFI_SMALLICON, SHGFI_SYSICONINDEX, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SHGetImageList,
    SHIL_EXTRALARGE, SHIL_JUMBO, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY,
};
use windows::core::PCWSTR;

/// File types whose icon differs per file.
const PER_FILE_EXTENSIONS: &[&str] =
    &["exe", "lnk", "ico", "cur", "ani", "url", "msc", "cpl", "scr", "appref-ms", "website", "msi"];

pub fn needs_item_icon(ext: &str, attrs: u32) -> bool {
    if attrs & ATTR_DIRECTORY != 0 {
        // Folders with a desktop.ini icon are marked read-only or system.
        return attrs & (ATTR_READONLY | ATTR_SYSTEM) != 0;
    }
    PER_FILE_EXTENSIONS.contains(&ext)
}

/// A file name the shell can look up by type without touching the disk.
fn type_probe(ext: &str, is_dir: bool) -> (Vec<u16>, FILE_FLAGS_AND_ATTRIBUTES) {
    if is_dir {
        (wide("folder"), FILE_ATTRIBUTE_DIRECTORY)
    } else if ext.is_empty() {
        (wide("file"), FILE_ATTRIBUTE_NORMAL)
    } else {
        (wide(format!("file.{ext}")), FILE_ATTRIBUTE_NORMAL)
    }
}

fn file_info(name: &[u16], attrs: FILE_FLAGS_AND_ATTRIBUTES, flags: SHGFI_FLAGS) -> Option<SHFILEINFOW> {
    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(PCWSTR(name.as_ptr()), attrs, Some(&mut info), size_of::<SHFILEINFOW>() as u32, flags)
    };
    (ok != 0).then_some(info)
}

pub fn type_name(ext: &str, is_dir: bool) -> Option<String> {
    let (name, attrs) = type_probe(ext, is_dir);
    let info = file_info(&name, attrs, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES)?;
    Some(from_wide_string(&info.szTypeName)).filter(|s| !s.is_empty())
}

/// The shell builds its icon cache and system image lists on first use; concurrent first calls from several
/// threads then return no icon. One thread initializes them while the others wait.
pub(super) fn init_shell_icons() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        ensure_com();
        let (name, attrs) = type_probe("", true);
        if let Some(info) = file_info(&name, attrs, SHGFI_USEFILEATTRIBUTES | SHGFI_ICON | SHGFI_SYSICONINDEX) {
            let _ = take_icon(info.hIcon);
        }
        for list in [SHIL_EXTRALARGE, SHIL_JUMBO] {
            let _: Option<IImageList> = unsafe { SHGetImageList(list as i32) }.ok();
        }
    });
}

pub fn type_icon(ext: &str, is_dir: bool, size: u32) -> Option<Image> {
    ensure_com();
    let (name, attrs) = type_probe(ext, is_dir);
    icon(&name, attrs, SHGFI_USEFILEATTRIBUTES, size)
}

pub fn item_icon(path: &Path, size: u32) -> Option<Image> {
    ensure_com();
    icon(&wide_shell(path), FILE_FLAGS_AND_ATTRIBUTES(0), SHGFI_FLAGS(0), size)
}

/// A custom command's program: the executable's own icon, found through `PATH` (and `PATHEXT`) when it is not an
/// absolute path; the generic program icon when it cannot be found.
pub fn program_icon(program: &str, size: u32) -> Option<Image> {
    let path = Path::new(program);
    let found = if path.is_absolute() { Some(path.to_path_buf()) } else { find_on_path(program) };
    match found {
        Some(path) => item_icon(&path, size),
        None => type_icon("exe", false, size),
    }
}

/// `program` in the `PATH` folders, with each `PATHEXT` extension when it has none.
fn find_on_path(program: &str) -> Option<std::path::PathBuf> {
    let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into());
    let has_ext = Path::new(program).extension().is_some();
    let dirs = std::env::var_os("PATH")?;
    std::env::split_paths(&dirs).find_map(|dir| {
        let plain = dir.join(program);
        if has_ext && plain.is_file() {
            return Some(plain);
        }
        exts.split(';').filter(|e| !e.is_empty()).map(|e| dir.join(format!("{program}{e}"))).find(|p| p.is_file())
    })
}

/// 16 and 32 px come directly from `SHGetFileInfo`; larger sizes from the system image lists (48 / 256 px).
pub(super) fn icon(name: &[u16], attrs: FILE_FLAGS_AND_ATTRIBUTES, flags: SHGFI_FLAGS, size: u32) -> Option<Image> {
    init_shell_icons();
    if size <= 32 {
        let small = if size <= 16 { SHGFI_SMALLICON } else { SHGFI_LARGEICON };
        let info = file_info(name, attrs, flags | SHGFI_ICON | small)?;
        return take_icon(info.hIcon);
    }
    let info = file_info(name, attrs, flags | SHGFI_SYSICONINDEX)?;
    from_image_lists(info.iIcon, size)
}

/// An icon of the system image lists (48 / 256 px) by its index, for sizes above 32 px.
pub(super) fn from_image_lists(index: i32, size: u32) -> Option<Image> {
    let from_list = |list: u32| -> Option<Image> {
        let list: IImageList = unsafe { SHGetImageList(list as i32) }.ok()?;
        take_icon(unsafe { list.GetIcon(index, ILD_TRANSPARENT.0) }.ok()?)
    };
    if size > 48 {
        // Types without a real 256 px icon get their 48 px icon centered in the jumbo list: use the 48 px one.
        if let Some(jumbo) = from_list(SHIL_JUMBO).filter(|i| covered_width(i) > i.width / 3) {
            return Some(jumbo);
        }
    }
    from_list(SHIL_EXTRALARGE)
}

/// Width of the non-transparent part of an image.
fn covered_width(image: &Image) -> u32 {
    let w = image.width as usize;
    let (mut min, mut max) = (usize::MAX, 0usize);
    for (i, px) in image.rgba.as_chunks::<4>().0.iter().enumerate() {
        if px[3] > 16 {
            min = min.min(i % w);
            max = max.max(i % w);
        }
    }
    if min == usize::MAX { 0 } else { (max - min + 1) as u32 }
}

/// Shell thumbnail (images, videos, documents with a preview handler); falls back to the own image decoder.
pub fn thumbnail(path: &Path, size: u32) -> Option<Image> {
    ensure_com();
    let name = wide_shell(path);
    let shell = (|| {
        let factory: IShellItemImageFactory =
            unsafe { SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None) }.ok()?;
        let side = size as i32;
        let flags = SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK;
        let bitmap = unsafe { factory.GetImage(SIZE { cx: side, cy: side }, flags) }.ok()?;
        take_bitmap(bitmap, true)
    })();
    match shell {
        Some(img) if img.width > size || img.height > size => shrink(img, size),
        Some(img) => Some(img),
        None => crate::thumbnail::image_thumbnail(path, size),
    }
}

fn shrink(img: Image, size: u32) -> Option<Image> {
    let buf = image::RgbaImage::from_raw(img.width, img.height, img.rgba)?;
    Some(crate::image_util::from_dynamic(image::DynamicImage::ImageRgba8(buf), size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_icons_in_all_sizes() {
        for (size, expect) in [(16, 16), (32, 32), (48, 48)] {
            let icon = type_icon("txt", false, size).unwrap();
            assert_eq!((icon.width, icon.height), (expect, expect));
            assert!(icon.is_visible());
        }
        let jumbo = type_icon("", true, 256).unwrap();
        assert!(jumbo.width >= 48 && jumbo.is_visible());
    }

    #[test]
    fn type_names() {
        assert!(type_name("txt", false).is_some_and(|n| !n.is_empty()));
        assert!(type_name("", true).is_some());
    }

    #[test]
    fn item_icon_of_an_executable() {
        let exe = std::env::current_exe().unwrap();
        assert!(needs_item_icon("exe", 0));
        assert!(!needs_item_icon("txt", 0));
        assert!(item_icon(&exe, 32).is_some());
    }

    #[test]
    fn thumbnail_of_png() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pic.png");
        image::RgbaImage::from_pixel(200, 100, image::Rgba([0, 0, 255, 255])).save(&file).unwrap();
        let thumb = thumbnail(&file, 64).unwrap();
        assert!(thumb.width <= 64 && thumb.height <= 64 && thumb.is_visible());
        let txt = dir.path().join("a.txt");
        std::fs::write(&txt, "x").unwrap();
        assert!(thumbnail(&txt, 64).is_none());
    }

    /// Icon workers run in parallel; the first calls must not fail while the shell initializes its icon cache.
    #[test]
    fn concurrent_first_use() {
        let exe = std::env::current_exe().unwrap();
        let workers: Vec<_> = (0..4)
            .map(|_| {
                let exe = exe.clone();
                std::thread::spawn(move || {
                    (0..10).all(|_| item_icon(&exe, 32).is_some() && type_icon("txt", false, 48).is_some())
                })
            })
            .collect();
        assert!(workers.into_iter().all(|w| w.join().unwrap()));
    }
}
