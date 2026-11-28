//! Virtual files: data objects that carry file contents instead of paths – Outlook attachments and mails, files
//! from a remote desktop session, items of other programs' archives. They have `FileGroupDescriptorW` (names,
//! attributes) and `FileContents` per item (a memory block, a stream, or a structured storage for Outlook mails).
//! filemar writes them into a temporary folder and handles them like dropped or pasted files (always a copy).

use super::data::{registered, with_hglobal};
use crate::windows::util::WinIo;
use filemar_fs::path::NameRules;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::Com::StructuredStorage::StgCreateDocfile;
use windows::Win32::System::Com::{
    DVASPECT_CONTENT, FORMATETC, IDataObject, STGC_DEFAULT, STGM_CREATE, STGM_READWRITE, STGM_SHARE_EXCLUSIVE,
    TYMED_HGLOBAL, TYMED_ISTORAGE, TYMED_ISTREAM,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::ReleaseStgMedium;
use windows::Win32::UI::Shell::{FILEDESCRIPTORW, FILEGROUPDESCRIPTORW};
use windows::core::{HSTRING, w};

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
/// `FD_FILESIZE`: the descriptor's size fields are set.
const FD_FILESIZE: u32 = 0x40;

/// One item of the descriptor: its position there (the `lindex` of its `FileContents`, also when items before it
/// were dropped), its relative path, whether it is a folder, and its size when the source says.
struct Item {
    index: i32,
    path: PathBuf,
    dir: bool,
    size: Option<u64>,
}

/// A virtual file drag or clipboard: where its items will be written and the top-level paths the app sees.
pub(crate) struct Virtual {
    pub dir: PathBuf,
    pub paths: Vec<PathBuf>,
}

/// The data object's virtual files, with their future paths in a fresh temporary folder (nothing is written yet).
pub(crate) fn describe(data: &IDataObject) -> Option<Virtual> {
    let items = items(data)?;
    // In filemar's own temporary folder, which is removed when filemar exits.
    let dir = crate::common::temp_dir::subfolder(&crate::windows::temp_folder::NativeTemp, "virtual").ok()?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for item in &items {
        let top = item.path.components().next().map(|c| dir.join(c.as_os_str()));
        if let Some(top) = top.filter(|t| !paths.contains(t)) {
            paths.push(top);
        }
    }
    (!paths.is_empty()).then_some(Virtual { dir, paths })
}

/// Writes every item of the data object below `dir` (call while the data object is valid: during the drop). An
/// item that cannot be written does not stop the others: they come back with their errors.
pub(crate) fn write(data: &IDataObject, dir: &Path) -> io::Result<Vec<(PathBuf, io::Error)>> {
    let items = items(data).ok_or_else(|| io::Error::other(filemar_i18n::t("platform.dropped_files_gone")))?;
    let format = registered(w!("FileContents")).ok_or_else(io::Error::last_os_error)?;
    std::fs::create_dir_all(dir)?;
    let mut failed = Vec::new();
    for item in &items {
        let target = dir.join(&item.path);
        let written = if item.dir {
            std::fs::create_dir_all(&target)
        } else {
            target
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| write_contents(data, format, item.index, &target, item.size))
        };
        if let Err(e) = written {
            failed.push((item.path.clone(), e));
        }
    }
    Ok(failed)
}

/// The descriptor's items with safe relative paths (no absolute paths, no `..`) of valid names (another
/// program's names may hold `:` or `?`, or end in a dot).
fn items(data: &IDataObject) -> Option<Vec<Item>> {
    let format = registered(w!("FileGroupDescriptorW"))?;
    let items = with_hglobal(data, format, read_descriptor).flatten()?;
    (!items.is_empty()).then_some(items)
}

fn read_descriptor(global: HGLOBAL) -> Option<Vec<Item>> {
    // SAFETY: the block belongs to the medium for the duration of the call; it is read only within its size.
    unsafe {
        let size = GlobalSize(global);
        let ptr = GlobalLock(global) as *const FILEGROUPDESCRIPTORW;
        if ptr.is_null() || size < size_of::<u32>() {
            return None;
        }
        let count = (*ptr).cItems as usize;
        let first = std::ptr::addr_of!((*ptr).fgd) as *const FILEDESCRIPTORW;
        let available = (size - size_of::<u32>()) / size_of::<FILEDESCRIPTORW>();
        let items = (0..count.min(available))
            .filter_map(|i| {
                // The descriptor is packed: copy it (and its fields) out before reading them.
                let d: FILEDESCRIPTORW = std::ptr::read_unaligned(first.add(i));
                let (chars, attrs, flags) = (d.cFileName, d.dwFileAttributes, d.dwFlags);
                let size =
                    (flags & FD_FILESIZE != 0).then(|| (u64::from(d.nFileSizeHigh) << 32) | u64::from(d.nFileSizeLow));
                let len = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
                let name = String::from_utf16_lossy(&chars[..len]);
                let path: PathBuf = Path::new(&name.replace('/', "\\"))
                    .components()
                    .filter_map(|c| match c {
                        Component::Normal(part) => Some(NameRules::WINDOWS.make_valid(&part.to_string_lossy())),
                        _ => None,
                    })
                    .collect();
                let dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
                (!path.as_os_str().is_empty()).then_some(Item { index: i as i32, path, dir, size })
            })
            .collect();
        let _ = GlobalUnlock(global);
        Some(items)
    }
}

/// Writes `FileContents` item `index` to `target`; `size` is the descriptor's (a memory block may be larger than
/// its content: `GlobalSize` rounds up).
fn write_contents(data: &IDataObject, format: u16, index: i32, target: &Path, size: Option<u64>) -> io::Result<()> {
    let request = FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: index,
        tymed: (TYMED_HGLOBAL.0 | TYMED_ISTREAM.0 | TYMED_ISTORAGE.0) as u32,
    };
    // SAFETY: the FORMATETC is fully initialized; on success we own the medium and release it below.
    let mut medium = unsafe { data.GetData(&request) }.io()?;
    let result = (|| -> io::Result<()> {
        if medium.tymed == TYMED_HGLOBAL.0 as u32 {
            // SAFETY: `tymed` says the union holds an HGLOBAL, valid while the medium lives.
            let global = unsafe { medium.u.hGlobal };
            // SAFETY: locked, read within its size and unlocked again.
            unsafe {
                let block = GlobalSize(global);
                let len = size.map_or(block, |s| block.min(usize::try_from(s).unwrap_or(usize::MAX)));
                let ptr = GlobalLock(global) as *const u8;
                if ptr.is_null() {
                    return Err(io::Error::other(filemar_i18n::t("platform.dropped_file_unreadable")));
                }
                let written = std::fs::write(target, std::slice::from_raw_parts(ptr, len));
                let _ = GlobalUnlock(global);
                written
            }
        } else if medium.tymed == TYMED_ISTREAM.0 as u32 {
            // SAFETY: `tymed` says the union holds a stream, valid while the medium lives.
            let stream = unsafe { medium.u.pstm.as_ref() }
                .ok_or_else(|| io::Error::other(filemar_i18n::t("platform.dropped_file_unreadable")))?;
            let mut file = std::fs::File::create(target)?;
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let mut read = 0u32;
                // SAFETY: `buf` is writable for its length; `read` receives the byte count.
                let hr = unsafe { stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut read)) };
                hr.ok().io()?;
                if read == 0 {
                    break;
                }
                file.write_all(&buf[..read as usize])?;
            }
            Ok(())
        } else if medium.tymed == TYMED_ISTORAGE.0 as u32 {
            // An Outlook mail: a compound file (.msg) copied storage to storage.
            // SAFETY: `tymed` says the union holds a storage, valid while the medium lives.
            let source = unsafe { medium.u.pstg.as_ref() }
                .ok_or_else(|| io::Error::other(filemar_i18n::t("platform.dropped_file_unreadable")))?;
            let name = HSTRING::from(target.as_os_str());
            let mode = STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE;
            // SAFETY: plain COM calls with valid arguments; the new storage is committed before it is released.
            unsafe {
                let dest = StgCreateDocfile(&name, mode, None).io()?;
                source.CopyTo(None, None, &dest).io()?;
                dest.Commit(STGC_DEFAULT.0 as u32).io()?;
            }
            Ok(())
        } else {
            Err(io::Error::other(filemar_i18n::t("platform.dropped_file_unreadable")))
        }
    })();
    // SAFETY: the medium came from `GetData` and is released exactly once.
    unsafe { ReleaseStgMedium(&mut medium) };
    result
}
