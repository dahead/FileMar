//! Shell item ID lists (PIDLs) of files in one folder: the way Explorer addresses items for its data objects
//! (drag source) and context menus.

use super::util::wide_path;
use std::io;
use std::path::PathBuf;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{ILFindLastID, ILFree, IShellFolder, SHBindToParent, SHParseDisplayName};
use windows::core::{Interface, PCWSTR};

/// An absolute PIDL allocated by the shell; freed on drop.
struct Pidl(*mut ITEMIDLIST);

impl Drop for Pidl {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `SHParseDisplayName`, is owned by this value and freed exactly once.
        unsafe { ILFree(Some(self.0)) };
    }
}

/// Items of one folder: the folder's `IShellFolder` and the absolute PIDLs of the items.
pub struct FolderItems {
    folder: IShellFolder,
    pidls: Vec<Pidl>,
}

impl FolderItems {
    /// Parses `paths` (all in one folder, at least one). Needs COM on the calling thread.
    pub fn new(paths: &[PathBuf]) -> io::Result<Self> {
        if paths.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "no items"));
        }
        let mut pidls = Vec::with_capacity(paths.len());
        for path in paths {
            let name = wide_path(path);
            let mut pidl = std::ptr::null_mut();
            // SAFETY: `name` is NUL-terminated and outlives the call; `pidl` receives a shell allocation that is
            // owned by `Pidl` from here on.
            unsafe { SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None) }?;
            pidls.push(Pidl(pidl));
        }
        // SAFETY: the PIDL is valid (parsed above); the returned folder is a counted COM reference.
        let folder: IShellFolder = unsafe { SHBindToParent(pidls[0].0, None) }?;
        Ok(Self { folder, pidls })
    }

    /// The items' last IDs, relative to the folder. They point into the absolute PIDLs, so they are valid as long
    /// as `self` is.
    fn children(&self) -> Vec<*const ITEMIDLIST> {
        // SAFETY: every PIDL is valid; `ILFindLastID` returns a pointer into it without allocating.
        self.pidls.iter().map(|pidl| unsafe { ILFindLastID(pidl.0) }.cast_const()).collect()
    }

    /// A UI object of the items (`IDataObject`, `IContextMenu`, ...), as Explorer creates it.
    pub fn ui_object<T: Interface>(&self, owner: HWND) -> io::Result<T> {
        let children = self.children();
        // SAFETY: the child PIDLs stay valid during the call (they point into `self.pidls`).
        Ok(unsafe { self.folder.GetUIObjectOf::<T>(owner, &children, None) }?)
    }
}
