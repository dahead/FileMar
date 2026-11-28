//! Shell item ID lists (PIDLs) of the selected files: the way Explorer addresses items for its data objects
//! (drag source) and context menus.

use super::util::wide_shell;
use crate::windows::util::WinIo;
use std::io;
use std::mem::ManuallyDrop;
use std::path::PathBuf;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, DEFCONTEXTMENU, IContextMenu, ILFindLastID, ILFree, IQueryAssociations, IShellFolder,
    IShellItemArray, SHBindToParent, SHCreateDefaultContextMenu, SHCreateShellItemArrayFromIDLists, SHGetDesktopFolder,
    SHParseDisplayName,
};
use windows::core::{IUnknown, Interface, PCWSTR};

/// An absolute PIDL allocated by the shell; freed on drop.
struct Pidl(*mut ITEMIDLIST);

impl Drop for Pidl {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `SHParseDisplayName`, is owned by this value and freed exactly once.
        unsafe { ILFree(Some(self.0)) };
    }
}

/// Shell items to act on together (a selection, which in search results or a plugin's virtual folder spans
/// several folders): their absolute PIDLs, and the folder they share, when they share one.
pub(crate) struct FolderItems {
    /// The common parent's `IShellFolder`; `None` when the items lie in different folders.
    folder: Option<IShellFolder>,
    pidls: Vec<Pidl>,
}

impl FolderItems {
    /// Parses `paths` (at least one). Needs COM on the calling thread.
    pub(super) fn new(paths: &[PathBuf]) -> io::Result<Self> {
        if paths.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, filemar_i18n::t("platform.no_items")));
        }
        let mut pidls = Vec::with_capacity(paths.len());
        for path in paths {
            let name = wide_shell(path);
            let mut pidl = std::ptr::null_mut();
            // SAFETY: `name` is NUL-terminated and outlives the call; `pidl` receives a shell allocation that is
            // owned by `Pidl` from here on.
            unsafe { SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None) }.io()?;
            pidls.push(Pidl(pidl));
        }
        let one_folder = paths.iter().all(|p| p.parent() == paths[0].parent());
        // SAFETY: the PIDL is valid (parsed above); the returned folder is a counted COM reference.
        let folder =
            if one_folder { Some(unsafe { SHBindToParent::<IShellFolder>(pidls[0].0, None) }.io()?) } else { None };
        Ok(Self { folder, pidls })
    }

    /// The items' last IDs, relative to their parent. They point into the absolute PIDLs, so they are valid as
    /// long as `self` is.
    fn children(&self) -> Vec<*const ITEMIDLIST> {
        // SAFETY: every PIDL is valid; `ILFindLastID` returns a pointer into it without allocating.
        self.pidls.iter().map(|pidl| unsafe { ILFindLastID(pidl.0) }.cast_const()).collect()
    }

    fn absolute(&self) -> Vec<*const ITEMIDLIST> {
        self.pidls.iter().map(|pidl| pidl.0.cast_const()).collect()
    }

    /// The items' data object (drag source, clipboard), as Explorer creates it. Items of several folders get one
    /// relative to the desktop, with their absolute IDs (a folder's `GetUIObjectOf` would read each item's last ID
    /// as one of its own children: the first folder's item of that name, or nothing).
    pub(crate) fn data_object(&self, owner: HWND) -> io::Result<IDataObject> {
        if let Some(folder) = &self.folder {
            let children = self.children();
            // SAFETY: the child PIDLs stay valid during the call (they point into `self.pidls`).
            return unsafe { folder.GetUIObjectOf::<IDataObject>(owner, &children, None) }.io();
        }
        // `SHCreateDataObject` over the desktop with absolute IDs has no file list (`CF_HDROP`) to give: a shell item
        // array of the items makes the data object Explorer gives its search results.
        let absolute = self.absolute();
        // SAFETY: the absolute PIDLs stay valid during the calls; the array and the object are counted references.
        unsafe {
            let array: IShellItemArray = SHCreateShellItemArrayFromIDLists(&absolute).io()?;
            array.BindToHandler::<_, IDataObject>(None, &BHID_DataObject).io()
        }
    }

    /// The items' context menu, as Explorer creates it. Items of several folders get the shell's default menu
    /// over the desktop with their absolute IDs; the first item's file type decides the menu's handlers.
    pub(super) fn context_menu(&self, owner: HWND) -> io::Result<IContextMenu> {
        if let Some(folder) = &self.folder {
            let children = self.children();
            // SAFETY: the child PIDLs stay valid during the call (they point into `self.pidls`).
            return unsafe { folder.GetUIObjectOf::<IContextMenu>(owner, &children, None) }.io();
        }
        // SAFETY: the first PIDL is valid; the folder and its association object are counted COM references.
        let association = unsafe {
            let mut last = std::ptr::null_mut();
            let parent: IShellFolder = SHBindToParent(self.pidls[0].0, Some(&mut last)).io()?;
            parent.GetUIObjectOf::<IQueryAssociations>(owner, &[last.cast_const()], None).ok()
        };
        let mut absolute: Vec<*mut ITEMIDLIST> = self.pidls.iter().map(|pidl| pidl.0).collect();
        let mut menu = DEFCONTEXTMENU {
            hwnd: owner,
            // SAFETY: plain call; the desktop folder is a counted COM reference.
            psf: ManuallyDrop::new(Some(unsafe { SHGetDesktopFolder() }.io()?)),
            cidl: absolute.len() as u32,
            apidl: absolute.as_mut_ptr(),
            punkAssociationInfo: ManuallyDrop::new(association.and_then(|a| a.cast::<IUnknown>().ok())),
            ..Default::default()
        };
        // SAFETY: `menu` is fully set up; the PIDL array and the references live until after the call.
        let created = unsafe { SHCreateDefaultContextMenu::<IContextMenu>(&menu) };
        // SAFETY: the two references were put in above and are released exactly once.
        unsafe {
            ManuallyDrop::drop(&mut menu.psf);
            ManuallyDrop::drop(&mut menu.punkAssociationInfo);
        }
        created.io()
    }
}
