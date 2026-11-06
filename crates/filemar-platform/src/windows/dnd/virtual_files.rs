//! Virtual files: data objects that carry file contents instead of paths – Outlook attachments and mails, files
//! from a remote desktop session, items of other programs' archives. They have `FileGroupDescriptorW` (names,
//! attributes) and `FileContents` per item (a memory block, a stream, or a structured storage for Outlook mails).
//! filemar writes them into a temporary folder and handles them like dropped or pasted files (always a copy).

use super::data::{registered, with_hglobal};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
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

/// One item of the descriptor: its relative path and whether it is a folder.
struct Item {
    path: PathBuf,
    dir: bool,
}

/// A virtual file drag or clipboard: where its items will be written and the top-level paths the app sees.
pub struct Virtual {
    pub dir: PathBuf,
    pub paths: Vec<PathBuf>,
}

/// The data object's virtual files, with their future paths in a fresh temporary folder (nothing is written yet).
pub fn describe(data: &IDataObject) -> Option<Virtual> {
    let items = items(data)?;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join("filemar-virtual").join(format!("{}-{n}", std::process::id()));
    let mut paths: Vec<PathBuf> = Vec::new();
    for item in &items {
        let top = item.path.components().next().map(|c| dir.join(c.as_os_str()));
        if let Some(top) = top.filter(|t| !paths.contains(t)) {
            paths.push(top);
        }
    }
    (!paths.is_empty()).then_some(Virtual { dir, paths })
}

/// Writes every item of the data object below `dir` (call while the data object is valid: during the drop).
pub fn write(data: &IDataObject, dir: &Path) -> io::Result<()> {
    let items = items(data).ok_or_else(|| io::Error::other("the virtual files are gone"))?;
    let format = registered(w!("FileContents")).ok_or_else(io::Error::last_os_error)?;
    std::fs::create_dir_all(dir)?;
    for (index, item) in items.iter().enumerate() {
        let target = dir.join(&item.path);
        if item.dir {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_contents(data, format, index as i32, &target)?;
    }
    Ok(())
}

/// The descriptor's items with safe relative paths (no absolute paths, no `..`).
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
                let (chars, attrs) = (d.cFileName, d.dwFileAttributes);
                let len = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
                let name = String::from_utf16_lossy(&chars[..len]);
                let path: PathBuf = Path::new(&name.replace('/', "\\"))
                    .components()
                    .filter_map(|c| match c {
                        Component::Normal(part) => Some(part),
                        _ => None,
                    })
                    .collect();
                let dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
                (!path.as_os_str().is_empty()).then_some(Item { path, dir })
            })
            .collect();
        let _ = GlobalUnlock(global);
        Some(items)
    }
}

/// Writes `FileContents` item `index` to `target`.
fn write_contents(data: &IDataObject, format: u16, index: i32, target: &Path) -> io::Result<()> {
    let request = FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: index,
        tymed: (TYMED_HGLOBAL.0 | TYMED_ISTREAM.0 | TYMED_ISTORAGE.0) as u32,
    };
    // SAFETY: the FORMATETC is fully initialized; on success we own the medium and release it below.
    let mut medium = unsafe { data.GetData(&request) }.map_err(io::Error::other)?;
    let result = (|| -> io::Result<()> {
        if medium.tymed == TYMED_HGLOBAL.0 as u32 {
            // SAFETY: `tymed` says the union holds an HGLOBAL, valid while the medium lives.
            let global = unsafe { medium.u.hGlobal };
            // SAFETY: locked, read within its size and unlocked again.
            unsafe {
                let size = GlobalSize(global);
                let ptr = GlobalLock(global) as *const u8;
                if ptr.is_null() {
                    return Err(io::Error::other("no file contents"));
                }
                let written = std::fs::write(target, std::slice::from_raw_parts(ptr, size));
                let _ = GlobalUnlock(global);
                written
            }
        } else if medium.tymed == TYMED_ISTREAM.0 as u32 {
            // SAFETY: `tymed` says the union holds a stream, valid while the medium lives.
            let stream = unsafe { medium.u.pstm.as_ref() }.ok_or_else(|| io::Error::other("no stream"))?;
            let mut file = std::fs::File::create(target)?;
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let mut read = 0u32;
                // SAFETY: `buf` is writable for its length; `read` receives the byte count.
                let hr = unsafe { stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut read)) };
                hr.ok().map_err(io::Error::other)?;
                if read == 0 {
                    break;
                }
                file.write_all(&buf[..read as usize])?;
            }
            Ok(())
        } else if medium.tymed == TYMED_ISTORAGE.0 as u32 {
            // An Outlook mail: a compound file (.msg) copied storage to storage.
            // SAFETY: `tymed` says the union holds a storage, valid while the medium lives.
            let source = unsafe { medium.u.pstg.as_ref() }.ok_or_else(|| io::Error::other("no storage"))?;
            let name = HSTRING::from(target.as_os_str());
            let mode = STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE;
            // SAFETY: plain COM calls with valid arguments; the new storage is committed before it is released.
            unsafe {
                let dest = StgCreateDocfile(&name, mode, None).map_err(io::Error::other)?;
                source.CopyTo(None, None, &dest).map_err(io::Error::other)?;
                dest.Commit(STGC_DEFAULT.0 as u32).map_err(io::Error::other)?;
            }
            Ok(())
        } else {
            Err(io::Error::other("unsupported file contents"))
        }
    })();
    // SAFETY: the medium came from `GetData` and is released exactly once.
    unsafe { ReleaseStgMedium(&mut medium) };
    result
}
