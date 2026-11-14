//! API 0.9: virtual file systems – naming levels and entries, profiles, changed entries and descriptions, the
//! levels filemar holds.

use super::{context, id, optional_id, read, status, text};
use crate::protocol::{Contribution, EntryList, FromHost, LogLevel, Profile, Query, Reply};
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{
    self, FmAddress, FmAddressSink, FmEntry, FmLevel, FmProfile, FmStatus, FmStr, FmStrList, FmStrListSink, FmStrSink,
    PROFILE_COLUMNS_MAX, SORT_DESCENDING, VIEW_LARGE_ICONS,
};
use std::ffi::c_void;

/// Whether `scheme` may name a virtual file system: a lowercase ASCII letter, then letters, digits, `+`, `-` and
/// `.`; at most 32 bytes.
pub(super) fn valid_scheme(scheme: &str) -> bool {
    let b = scheme.as_bytes();
    (1..=32).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter().all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.'))
}

pub(super) unsafe extern "C" fn entries_path(
    host: *mut c_void,
    folder: FmStr,
    segments: FmStrList,
    user: *mut c_void,
    sink: FmStrSink,
) -> FmStatus {
    // SAFETY: our pointer, borrowed strings and the plugin's sink (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, folder) = (context(host), id(folder)?);
            let has_scheme = matches!(
                ctx.registry().get(folder),
                Some(Contribution::VirtualFolder(v)) if !v.scheme.is_empty()
            );
            if !has_scheme {
                return Err(FmStatus::NOT_FOUND);
            }
            let segments = segments.as_slice().iter().map(|&s| text(s)).collect::<Result<Vec<_>, _>>()?;
            let path = filemar_core::chain::path(&ctx.id, folder, &segments);
            sink(user, FmStr::new(&path));
            Ok(())
        })()
    })
}

/// Whether `path` is a level or an entry of one of `ctx`'s virtual file systems.
fn own(ctx: &super::HostContext, path: &str) -> bool {
    virtual_folder::vfs_level(std::path::Path::new(path)).is_some_and(|p| p.plugin == ctx.id)
}

pub(super) unsafe extern "C" fn entries_address(
    host: *mut c_void,
    path: FmStr,
    user: *mut c_void,
    sink: FmAddressSink,
) -> FmStatus {
    // SAFETY: our pointer, a borrowed string and the plugin's sink (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, path) = (context(host), text(path)?);
            let level = virtual_folder::vfs_level(std::path::Path::new(path)).filter(|p| p.plugin == ctx.id);
            let level = level.ok_or(FmStatus::NOT_FOUND)?;
            let segments: Vec<_> = filemar_core::chain::segments(level.argument).collect();
            let list: Vec<FmStr> = segments.iter().map(|s| FmStr::new(s)).collect();
            let address = FmAddress {
                size: size_of::<FmAddress>(),
                folder: FmStr::new(level.folder),
                segments: FmStrList::new(&list),
            };
            sink(user, &address);
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn register_profile(host: *mut c_void, profile: *const FmProfile) -> FmStatus {
    // SAFETY: our pointer and a profile valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, p) = (context(host), read(profile)?);
            let columns = p.columns.as_slice();
            let known =
                p.sort_order <= SORT_DESCENDING && p.view <= VIEW_LARGE_ICONS && p.capabilities & !abi::CAN_ALL == 0;
            if columns.len() > PROFILE_COLUMNS_MAX || !known {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let columns = columns.iter().map(|&c| text(c).map(str::to_owned)).collect::<Result<Vec<_>, _>>()?;
            let (sort, group_by) = (text(p.sort)?, optional_id(p.group_by)?);
            let mut registry = ctx.registry();
            let own_column = |id: &str| matches!(registry.get(id), Some(Contribution::Column(_)));
            let known = |column: &String| match column.strip_prefix(abi::COLUMN_PLUGIN_PREFIX) {
                Some(id) => own_column(id),
                None => abi::ENTRY_COLUMNS.contains(&column.as_str()),
            };
            if !columns.iter().all(known) || (!group_by.is_empty() && !own_column(group_by)) {
                return Err(FmStatus::NOT_FOUND);
            }
            if !sort.is_empty() && !columns.iter().any(|c| c == sort) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let profile = Profile {
                id: id(p.id)?.to_owned(),
                columns,
                sort: sort.to_owned(),
                sort_order: p.sort_order,
                group_by: group_by.to_owned(),
                view: p.view,
                capabilities: p.capabilities,
            };
            // A profile of this id is replaced; anything else under the id keeps it.
            let contribution = Contribution::Profile(profile);
            match registry.get(contribution.id()) {
                Some(Contribution::Profile(_)) => registry.replace(contribution.clone()),
                None if !registry.contains(contribution.id()) => registry.add(&[], contribution.clone()),
                _ => return Err(FmStatus::DUPLICATE_ID),
            }
            // Sent while holding the lock, so a racing `unregister` cannot overtake it.
            ctx.send(FromHost::Contribute { plugin: ctx.plugin, contribution });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn level_changed(host: *mut c_void, path: FmStr, level: *const FmLevel) -> FmStatus {
    // SAFETY: our pointer, a borrowed string and a description valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, path) = (context(host), text(path)?);
            if !own(ctx, path) {
                return Err(FmStatus::NOT_FOUND);
            }
            let level = crate::runtime::entries::copy_level(level).map_err(|e| {
                ctx.log(LogLevel::Error, format!("level_changed: {e}"));
                FmStatus::INVALID_ARGUMENT
            })?;
            ctx.send(FromHost::LevelChanged { plugin: ctx.plugin, path: path.to_owned(), level });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn entries_changed(
    host: *mut c_void,
    path: FmStr,
    added: *const FmEntry,
    added_count: usize,
    changed: *const FmEntry,
    changed_count: usize,
    removed: FmStrList,
) -> FmStatus {
    // SAFETY: our pointer and entries, strings and lists valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, path) = (context(host), text(path)?);
            if !own(ctx, path) {
                return Err(FmStatus::NOT_FOUND);
            }
            let copy = |ptr, count| -> Result<EntryList, FmStatus> {
                crate::runtime::entries::copy_entries(ptr, count).map_err(|e| {
                    ctx.log(LogLevel::Error, format!("entries_changed: {e}"));
                    FmStatus::INVALID_ARGUMENT
                })
            };
            let (added, changed) = (copy(added, added_count)?, copy(changed, changed_count)?);
            let removed = removed.as_slice().iter().map(|&s| text(s).map(str::to_owned)).collect::<Result<_, _>>()?;
            ctx.send(FromHost::EntriesChanged { plugin: ctx.plugin, path: path.to_owned(), added, changed, removed });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn get_held_folders(
    host: *mut c_void,
    user: *mut c_void,
    sink: FmStrListSink,
) -> FmStatus {
    // SAFETY: our pointer and the plugin's sink (ABI contract).
    status(unsafe {
        (|| {
            let Reply::Paths(paths) = context(host).fetch(Query::HeldFolders)? else { return Err(FmStatus::FAILED) };
            let list: Vec<FmStr> = paths.iter().map(|p| FmStr::new(p)).collect();
            sink(user, FmStrList::new(&list));
            Ok(())
        })()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn schemes_are_lowercase_names() {
        assert!(super::valid_scheme("sftp") && super::valid_scheme("svn+ssh") && super::valid_scheme("a.b-1"));
        assert!(!super::valid_scheme("") && !super::valid_scheme("SFTP") && !super::valid_scheme("1x"));
        assert!(!super::valid_scheme("a:b") && !super::valid_scheme(&"a".repeat(33)));
    }
}
