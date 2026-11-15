//! The folders pinned in Explorer's Quick access (Home on Windows 11): the navigation pane's Pinned section, and
//! pinning / unpinning from filemar. Quick access also lists frequently used folders; a pinned one offers the
//! language-independent verb `unpinfromhome` in its context menu, an unpinned folder `pintohome`. Where no item
//! offers the verb (older systems, other verb names), all its folders are returned.

use super::util::{ensure_com, wide_shell};
use crate::windows::util::WinIo;
use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FOLDER};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, BHID_SFUIObject, CMF_NORMAL, CMINVOKECOMMANDINFO, GCS_VERBW, IContextMenu, IEnumShellItems,
    IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemID, SW_SHOWNORMAL,
};
use windows::core::{PCSTR, PCWSTR, PSTR, w};

const FIRST_ID: u32 = 1;
const LAST_ID: u32 = 0x7fff;

/// Pinned Quick access folders in Explorer's order. Blocking (shell enumeration): call it from a worker.
pub fn pinned_folders() -> Vec<PathBuf> {
    ensure_com();
    let mut all = Vec::new();
    let mut pinned = Vec::new();
    // SAFETY: COM calls on interfaces created here; returned strings are freed with CoTaskMemFree.
    unsafe {
        let quick_access = w!("shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}");
        let Ok(home) = SHCreateItemFromParsingName::<_, _, IShellItem>(quick_access, None) else { return all };
        let Ok(items) = home.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return all };
        loop {
            let mut batch = [None];
            let mut fetched = 0u32;
            if items.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = batch[0].take() else { break };
            let wanted = SFGAO_FOLDER | SFGAO_FILESYSTEM;
            if item.GetAttributes(wanted).map_or(true, |a| a & wanted != wanted) {
                continue;
            }
            let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) else { continue };
            let path = PathBuf::from(String::from_utf16_lossy(name.as_wide()));
            CoTaskMemFree(Some(name.0 as *const _));
            if is_pinned(&item) {
                pinned.push(path.clone());
            }
            all.push(path);
        }
    }
    if pinned.is_empty() { all } else { pinned }
}

/// The item's context menu offers "Unpin from Quick access".
unsafe fn is_pinned(item: &IShellItem) -> bool {
    // SAFETY: forwarded to `with_verb` (the caller holds a valid item).
    unsafe { with_verb(item, "unpinfromhome", |_, _| ()).is_some() }
}

/// Pins `path` to Explorer's Quick access, or unpins it, through the verb its context menu offers ("pintohome",
/// "unpinfromhome"). Blocking: call it from a worker.
pub fn set_pinned(path: &Path, pin: bool) -> io::Result<()> {
    ensure_com();
    let verb = if pin { "pintohome" } else { "unpinfromhome" };
    let wide = wide_shell(path);
    // SAFETY: the shell item is created from a NUL-terminated path; the menu and its command are used while alive.
    unsafe {
        let item = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide.as_ptr()), None).io()?;
        let invoked = with_verb(&item, verb, |menu, offset| {
            // The verb is passed as MAKEINTRESOURCE(offset): an integer in the pointer field.
            let info = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                lpVerb: PCSTR(offset as usize as *const u8),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            menu.InvokeCommand(&info)
        });
        match invoked {
            Some(result) => result.io(),
            None => Err(io::Error::new(io::ErrorKind::Unsupported, "Explorer offers no such command for this folder")),
        }
    }
}

/// Runs `f` with the item's context menu and the offset of `verb` in it, if the menu offers that verb.
unsafe fn with_verb<T>(item: &IShellItem, verb: &str, f: impl FnOnce(&IContextMenu, u32) -> T) -> Option<T> {
    // SAFETY: the menu is created and destroyed here; command strings are written into a local buffer.
    unsafe {
        let menu = item.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject).ok()?;
        let hmenu = CreatePopupMenu().ok()?;
        let mut found = None;
        if menu.QueryContextMenu(hmenu, 0, FIRST_ID, LAST_ID, CMF_NORMAL).is_ok() {
            for pos in 0..GetMenuItemCount(Some(hmenu)).max(0) {
                let id = GetMenuItemID(hmenu, pos);
                if id == u32::MAX || id < FIRST_ID {
                    continue;
                }
                let mut buf = [0u16; 64];
                let text = PSTR(buf.as_mut_ptr().cast());
                let offset = id - FIRST_ID;
                if menu.GetCommandString(offset as usize, GCS_VERBW, None, text, buf.len() as u32).is_ok() {
                    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    if String::from_utf16_lossy(&buf[..len]).eq_ignore_ascii_case(verb) {
                        found = Some(offset);
                        break;
                    }
                }
            }
        }
        let result = found.map(|offset| f(&menu, offset));
        let _ = DestroyMenu(hmenu);
        result
    }
}
