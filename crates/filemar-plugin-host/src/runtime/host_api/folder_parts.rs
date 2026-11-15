//! API 0.9: a plugin's data of a folder in three parts – the marks of its items, the values of a field for its
//! items, the status bar text –, each replacing itself only. The plugin names an item by its full path; filemar
//! keeps the items of a real folder by name.

use super::{context, id, status, text};
use crate::protocol::{Contribution, FolderPart, FromHost};
use filemar_plugin_api::abi::{self, FmItemMark, FmItemValue, FmStatus, FmStr, VALUE_NONE, VALUE_NUMBER, VALUE_TEXT};
use std::ffi::c_void;
use std::path::Path;

/// Most items one part may name (a folder rarely has more; filemar's lists handle a few hundred thousand).
const MAX_ITEMS: usize = 1 << 20;

/// What filemar knows the item `item` of `folder` by: its name in a real folder, its path among nodes and in a
/// virtual folder. `None`: it is not in the folder.
fn known_as<'a>(folder: &str, item: &'a str) -> Option<&'a str> {
    let path = Path::new(folder);
    if filemar_core::virtual_folder::is_virtual(path) || filemar_core::virtual_folder::vfs_level(path).is_some() {
        return Some(item);
    }
    let rest = item.strip_prefix(folder)?;
    // A root (`/`, `C:\`) ends with its separator.
    let name = if folder.ends_with(['/', '\\']) { rest } else { rest.strip_prefix(['/', '\\'])? };
    (!name.is_empty() && !name.contains(['/', '\\'])).then_some(name)
}

/// # Safety
/// The string must be valid for the call.
unsafe fn folder_of<'a>(folder: FmStr) -> Result<&'a str, FmStatus> {
    // SAFETY: forwarded.
    let folder = unsafe { text(folder) }?;
    if folder.is_empty() { Err(FmStatus::INVALID_ARGUMENT) } else { Ok(folder) }
}

pub(super) unsafe extern "C" fn set_item_marks(
    host: *mut c_void,
    folder: FmStr,
    marks: *const FmItemMark,
    count: usize,
) -> FmStatus {
    // SAFETY: our pointer, a borrowed string and `count` elements valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, folder) = (context(host), folder_of(folder)?);
            if count > MAX_ITEMS {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let mut named = Vec::with_capacity(count);
            for m in abi::elements(marks, count).ok_or(FmStatus::INVALID_ARGUMENT)? {
                let (item, mark) = (text(m.item)?, text(m.mark)?);
                if let Some(name) = known_as(folder, item) {
                    named.push((name.to_owned(), mark.to_owned()));
                }
            }
            let part = FolderPart::Marks(named);
            ctx.send(FromHost::FolderPart { plugin: ctx.plugin, folder: folder.to_owned(), part });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn set_item_values(
    host: *mut c_void,
    folder: FmStr,
    field: FmStr,
    values: *const FmItemValue,
    count: usize,
) -> FmStatus {
    // SAFETY: as `set_item_marks`.
    status(unsafe {
        (|| {
            let (ctx, folder, field) = (context(host), folder_of(folder)?, id(field)?);
            if count > MAX_ITEMS {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            if !matches!(ctx.registry().get(field), Some(Contribution::Field(_))) {
                return Err(FmStatus::NOT_FOUND);
            }
            let mut named = Vec::with_capacity(count);
            for v in abi::elements(values, count).ok_or(FmStatus::INVALID_ARGUMENT)? {
                let item = text(v.item)?;
                let value = match v.value.kind {
                    VALUE_NONE => continue,
                    VALUE_TEXT => text(v.value.text)?.to_owned(),
                    VALUE_NUMBER => v.value.number.to_string(),
                    _ => return Err(FmStatus::UNSUPPORTED),
                };
                if let Some(name) = known_as(folder, item) {
                    named.push((name.to_owned(), value));
                }
            }
            let part = FolderPart::Values { field: field.to_owned(), values: named };
            ctx.send(FromHost::FolderPart { plugin: ctx.plugin, folder: folder.to_owned(), part });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn set_folder_status(host: *mut c_void, folder: FmStr, status_text: FmStr) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, folder) = (context(host), folder_of(folder)?);
            let part = FolderPart::Status(text(status_text)?.to_owned());
            ctx.send(FromHost::FolderPart { plugin: ctx.plugin, folder: folder.to_owned(), part });
            Ok(())
        })()
    })
}

#[cfg(test)]
mod tests {
    use super::known_as;

    #[test]
    fn an_item_of_a_real_folder_is_known_by_its_name_and_a_node_by_its_path() {
        assert_eq!(known_as("/home/u", "/home/u/a.txt"), Some("a.txt"));
        assert_eq!(known_as("/", "/a.txt"), Some("a.txt"));
        assert_eq!(known_as("C:\\", "C:\\a.txt"), Some("a.txt"));
        assert_eq!(known_as("C:\\d", "C:\\d\\a.txt"), Some("a.txt"));
        assert_eq!(known_as("/home/u", "/home/u/sub/a.txt"), None, "deeper");
        assert_eq!(known_as("/home/u", "/home/user/a.txt"), None, "another folder");
        assert_eq!(known_as("/home/u", "/home/u"), None, "the folder itself");
        let level = "::Vfs:p/root";
        assert_eq!(known_as(level, "::Vfs:p/root/x"), Some("::Vfs:p/root/x"));
        assert_eq!(known_as("::Vfs:tags/tag/1", "/home/u/a.txt"), Some("/home/u/a.txt"), "a node of a real file");
    }
}
