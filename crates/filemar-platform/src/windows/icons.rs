//! Shell icons, type names and thumbnails.

use super::gdi::{take_bitmap, take_icon};
use super::util::{ShellPath, ensure_com, from_wide_string};
use crate::types::Image;
use filemar_fs::listing::{Attr, Attrs, Ext, FileType, ItemKind};
use std::path::Path;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHFILEINFOW, SHGFI_FLAGS, SHGFI_ICON, SHGFI_LARGEICON,
    SHGFI_SMALLICON, SHGFI_SYSICONINDEX, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SHGetImageList,
    SHIL_EXTRALARGE, SHIL_JUMBO, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY,
};

/// File types whose icon differs per file.
const PER_FILE_EXTENSIONS: &[&str] =
    &["exe", "lnk", "ico", "cur", "ani", "url", "msc", "cpl", "scr", "appref-ms", "website", "msi"];

pub(super) fn needs_item_icon(ext: Option<&Ext>, kind: ItemKind, attrs: Attrs) -> bool {
    if kind.is_folder() {
        // Folders with a desktop.ini icon are marked read-only or system.
        return attrs.has(Attr::ReadOnly) || attrs.has(Attr::System);
    }
    ext.is_some_and(|e| PER_FILE_EXTENSIONS.contains(&e.as_str()))
}

/// A file name the shell can look up by type without touching the disk; `None` when the extension has a NUL.
fn type_probe(ty: &FileType) -> Option<(ShellPath, FILE_FLAGS_AND_ATTRIBUTES)> {
    let (name, attrs) = match ty {
        FileType::Folder => ("folder".to_owned(), FILE_ATTRIBUTE_DIRECTORY),
        FileType::File(None) => ("file".to_owned(), FILE_ATTRIBUTE_NORMAL),
        FileType::File(Some(ext)) => (format!("file.{ext}"), FILE_ATTRIBUTE_NORMAL),
    };
    Some((ShellPath::new(Path::new(&name)).ok()?, attrs))
}

fn file_info(name: &ShellPath, attrs: FILE_FLAGS_AND_ATTRIBUTES, flags: SHGFI_FLAGS) -> Option<SHFILEINFOW> {
    let mut info = SHFILEINFOW::default();
    // SAFETY: a `ShellPath` ends with a NUL; `info` has the announced size.
    let ok =
        unsafe { SHGetFileInfoW(name.as_pcwstr(), attrs, Some(&mut info), size_of::<SHFILEINFOW>() as u32, flags) };
    (ok != 0).then_some(info)
}

pub(super) fn type_name(ty: &FileType) -> Option<String> {
    let (name, attrs) = type_probe(ty)?;
    let info = file_info(&name, attrs, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES)?;
    Some(from_wide_string(&info.szTypeName)).filter(|s| !s.is_empty())
}

/// The shell builds its icon cache and system image lists on first use; concurrent first calls from several
/// threads then return no icon. One thread initializes them while the others wait.
pub(super) fn init_shell_icons() {
    // Run once per process: the shell's icon cache is built once.
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        ensure_com();
        if let Some((name, attrs)) = type_probe(&FileType::Folder)
            && let Some(info) = file_info(&name, attrs, SHGFI_USEFILEATTRIBUTES | SHGFI_ICON | SHGFI_SYSICONINDEX)
        {
            let _ = take_icon(info.hIcon);
        }
        for list in [SHIL_EXTRALARGE, SHIL_JUMBO] {
            // SAFETY: COM is initialized on this thread (`ensure_com` above); no memory is passed in.
            let _: Option<IImageList> = unsafe { SHGetImageList(list as i32) }.ok();
        }
    });
}

pub(super) fn type_icon(ty: &FileType, size: u32) -> Option<Image> {
    ensure_com();
    let (name, attrs) = type_probe(ty)?;
    icon(&name, attrs, SHGFI_USEFILEATTRIBUTES, size)
}

pub(super) fn item_icon(path: &Path, size: u32) -> Option<Image> {
    ensure_com();
    icon(&ShellPath::new(path).ok()?, FILE_FLAGS_AND_ATTRIBUTES(0), SHGFI_FLAGS(0), size)
}

/// A custom command's program: the executable's own icon, found through `PATH` (and `PATHEXT`) when it is not an
/// absolute path; the generic program icon when it cannot be found.
pub(super) fn program_icon(program: &str, size: u32) -> Option<Image> {
    let path = Path::new(program);
    let found = if path.is_absolute() { Some(path.to_path_buf()) } else { find_on_path(program) };
    match found {
        Some(path) => item_icon(&path, size),
        None => type_icon(&FileType::File(Ext::parse("exe")), size),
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
pub(super) fn icon(name: &ShellPath, attrs: FILE_FLAGS_AND_ATTRIBUTES, flags: SHGFI_FLAGS, size: u32) -> Option<Image> {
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
        // SAFETY: no memory is passed in; the system's image lists exist for the life of the process.
        let list: IImageList = unsafe { SHGetImageList(list as i32) }.ok()?;
        // SAFETY: a COM call on the live interface from the line above; the icon it returns is destroyed by
        // `take_icon`.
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
    let mut span: Option<(usize, usize)> = None;
    for (i, px) in image.rgba.as_chunks::<4>().0.iter().enumerate() {
        if px[3] > 16 {
            let x = i % w;
            span = Some(span.map_or((x, x), |(min, max)| (min.min(x), max.max(x))));
        }
    }
    span.map_or(0, |(min, max)| (max - min + 1) as u32)
}

/// Shell thumbnail (images, videos, documents with a preview handler); falls back to the own image decoder.
pub(super) fn thumbnail(path: &Path, size: u32) -> Option<Image> {
    ensure_com();
    let name = ShellPath::new(path).ok()?;
    let shell = (|| {
        // SAFETY: `name` is a `ShellPath`, and COM is initialized on this thread.
        let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(name.as_pcwstr(), None) }.ok()?;
        let side = size as i32;
        let flags = SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK;
        // SAFETY: a COM call on the live interface; the bitmap it returns is deleted by `take_bitmap`.
        let bitmap = unsafe { factory.GetImage(SIZE { cx: side, cy: side }, flags) }.ok()?;
        take_bitmap(bitmap, true)
    })();
    match shell {
        Some(img) if img.width > size || img.height > size => shrink(img, size),
        Some(img) => Some(img),
        None => crate::common::thumbnail::image_thumbnail(path, size),
    }
}

fn shrink(img: Image, size: u32) -> Option<Image> {
    let buf = image::RgbaImage::from_raw(img.width, img.height, img.rgba)?;
    Some(crate::common::image_util::from_dynamic(image::DynamicImage::ImageRgba8(buf), size))
}
