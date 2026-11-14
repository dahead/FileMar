//! API 0.4: the plugin's id, navigation pane sections and their entries, virtual folders.

use super::{context, id, optional_id, read, status, text};
use crate::protocol::{Contribution, FromHost, SidebarEntry, VirtualFolder};
use filemar_plugin_api::abi::{
    self, COLUMN_PLUGIN_PREFIX, FmSidebarEntry, FmSidebarSection, FmStatus, FmStr, FmVirtualFolder, SORT_DESCENDING,
    VIEW_LARGE_ICONS, VIRTUAL_ALL,
};
use std::ffi::c_void;

/// Most entries of one navigation pane section.
const MAX_ENTRIES: usize = 1000;

pub(super) unsafe extern "C" fn plugin_id(host: *mut c_void) -> FmStr {
    // SAFETY: our pointer (ABI contract); the string lives as long as the context.
    FmStr::new(&unsafe { context(host) }.id)
}

pub(super) unsafe extern "C" fn register_sidebar_section(
    host: *mut c_void,
    section: *const FmSidebarSection,
) -> FmStatus {
    // SAFETY: our pointer and a section valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let s = read(section)?;
            let (id, title) = (id(s.id)?.to_owned(), text(s.title)?.to_owned());
            let contribution = Contribution::SidebarSection { id, title, node: String::new() };
            context(host).contribute(&[], contribution)
        })()
    })
}

pub(super) unsafe extern "C" fn set_sidebar_entries(
    host: *mut c_void,
    section: FmStr,
    entries: *const FmSidebarEntry,
    count: usize,
) -> FmStatus {
    // SAFETY: our pointer, a borrowed string and `count` entries readable for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, section) = (context(host), id(section)?);
            // The entries of a section that shows a node's children are those children.
            match ctx.registry().get(section) {
                Some(Contribution::SidebarSection { node, .. }) if node.is_empty() => {}
                Some(Contribution::SidebarSection { .. }) => return Err(FmStatus::UNSUPPORTED),
                _ => return Err(FmStatus::NOT_FOUND),
            }
            if count > MAX_ENTRIES || (count > 0 && entries.is_null()) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let entries = abi::elements(entries, count)
                .ok_or(FmStatus::INVALID_ARGUMENT)?
                .map(|e| {
                    let icon = optional_id(e.icon)?;
                    if !icon.is_empty() && !ctx.registry().is_icon(icon) {
                        return Err(FmStatus::NOT_FOUND);
                    }
                    Ok(SidebarEntry {
                        label: text(e.label)?.to_owned(),
                        path: text(e.path)?.to_owned(),
                        tooltip: text(e.tooltip)?.to_owned(),
                        icon: icon.to_owned(),
                        color: e.color,
                        color_dark: e.color_dark,
                        node_type: String::new(),
                    })
                })
                .collect::<Result<Vec<_>, FmStatus>>()?;
            ctx.send(FromHost::SidebarEntries { plugin: ctx.plugin, section: section.to_owned(), entries });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn register_virtual_folder(host: *mut c_void, folder: *const FmVirtualFolder) -> FmStatus {
    // SAFETY: as `register_sidebar_section`.
    status(unsafe {
        (|| {
            let (ctx, f) = (context(host), read(folder)?);
            if f.flags & !VIRTUAL_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let icon = optional_id(f.icon)?;
            if !icon.is_empty() && !ctx.registry().is_icon(icon) {
                return Err(FmStatus::NOT_FOUND);
            }
            if f.sort_order > SORT_DESCENDING || f.view > VIEW_LARGE_ICONS {
                return Err(FmStatus::UNSUPPORTED);
            }
            let sort = text(f.sort)?;
            if !sort.is_empty() && !valid_column(sort) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let folder = VirtualFolder {
                id: id(f.id)?.to_owned(),
                title: text(f.title)?.to_owned(),
                icon: icon.to_owned(),
                flags: f.flags,
                sort: sort.to_owned(),
                sort_order: f.sort_order,
                group_by: optional_id(f.group_by)?.to_owned(),
                view: f.view,
                ..VirtualFolder::default()
            };
            ctx.contribute(&[], Contribution::VirtualFolder(folder))
        })()
    })
}

/// A sort or group column's text: a built-in column or `plugin:` and a column id (whose existence filemar checks).
pub(super) fn valid_column(column: &str) -> bool {
    const BUILT_IN: [&str; 7] = ["name", "modified", "type", "size", "created", "accessed", "changed"];
    match column.strip_prefix(COLUMN_PLUGIN_PREFIX) {
        Some(id) => crate::valid_id(id),
        None => BUILT_IN.contains(&column),
    }
}
