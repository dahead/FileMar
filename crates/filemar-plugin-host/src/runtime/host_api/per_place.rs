//! API 0.9's registrations that say one thing each: a context menu entry for one place, a provider of one kind,
//! the drives an icon stands for, and a navigation pane section that shows the children of a node.

use super::{HostContext, context, id, read, status, text, texts};
use crate::protocol::kinds::{
    MENU_BACKGROUND, MENU_DRIVES, MENU_FILES, MENU_FOLDERS, MENU_SIDEBAR, PROVIDE_FOLDERS, PROVIDER_ICON,
    PROVIDER_PREVIEW, PROVIDER_PROPERTIES, PROVIDER_THUMBNAIL, PROVIDER_VIEWER,
};
use crate::protocol::{Action, Contribution, MENU_NODES, Provider};
use filemar_plugin_api::abi::{
    DRIVE_ALL, FmDriveMenuItem, FmFileMenuItem, FmFileTypes, FmMenuEntry, FmNodeMenuItem, FmNodeSection,
    FmPreviewProvider, FmPropertiesProvider, FmStatus, FmStr, FmStrList,
};
use std::ffi::c_void;

/// What a menu entry has besides its id, command and parent menu, by its place.
#[derive(Default)]
struct Place {
    targets: u32,
    extensions: Vec<String>,
    drive_kinds: u32,
    node_types: Vec<String>,
}

/// Registers the menu entry `item` of `command` for `place`, shown in the plugin's menu `parent` (empty: none).
///
/// # Safety
/// The strings must be valid for the call.
unsafe fn menu_item(
    ctx: &HostContext,
    item: FmStr,
    command: FmStr,
    parent: FmStr,
    place: Place,
) -> Result<(), FmStatus> {
    // SAFETY: forwarded.
    let (item, command, parent) = unsafe { (id(item)?, id(command)?, super::level::parent(ctx, parent)?) };
    if !ctx.registry().is_command(command) {
        return Err(FmStatus::NOT_FOUND);
    }
    let Place { targets, extensions, drive_kinds, node_types } = place;
    let contribution = Contribution::MenuItem {
        id: item.to_owned(),
        command: command.to_owned(),
        targets,
        extensions,
        drive_kinds,
        node_types,
        parent: parent.clone(),
    };
    ctx.contribute(&[command, &parent], contribution)
}

/// Registers the entry `e` that needs nothing but its command for the place `targets`.
///
/// # Safety
/// The entry's strings must be valid for the call.
pub(super) unsafe fn plain_entry(ctx: &HostContext, e: &FmMenuEntry, targets: u32) -> Result<(), FmStatus> {
    // SAFETY: forwarded.
    unsafe { menu_item(ctx, e.id, e.command, e.parent, Place { targets, ..Place::default() }) }
}

/// # Safety
/// `host` must be the plugin's context and `entry` null or valid for the call.
unsafe fn plain(host: *mut c_void, entry: *const FmMenuEntry, targets: u32) -> FmStatus {
    // SAFETY: guaranteed by the caller; `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, e) = (context(host), read(entry)?);
            plain_entry(ctx, &e, targets)
        })()
    })
}

pub(super) unsafe extern "C" fn register_file_menu_item(host: *mut c_void, item: *const FmFileMenuItem) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, m) = (context(host), read(item)?);
            let place = Place { targets: MENU_FILES, extensions: texts(m.extensions)?, ..Place::default() };
            menu_item(ctx, m.id, m.command, m.parent, place)
        })()
    })
}

pub(super) unsafe extern "C" fn register_folder_menu_item(host: *mut c_void, item: *const FmMenuEntry) -> FmStatus {
    // SAFETY: as `register_file_menu_item`.
    unsafe { plain(host, item, MENU_FOLDERS) }
}

pub(super) unsafe extern "C" fn register_background_menu_item(host: *mut c_void, item: *const FmMenuEntry) -> FmStatus {
    // SAFETY: as `register_file_menu_item`.
    unsafe { plain(host, item, MENU_BACKGROUND) }
}

pub(super) unsafe extern "C" fn register_sidebar_menu_item(host: *mut c_void, item: *const FmMenuEntry) -> FmStatus {
    // SAFETY: as `register_file_menu_item`.
    unsafe { plain(host, item, MENU_SIDEBAR) }
}

pub(super) unsafe extern "C" fn register_drive_menu_item(host: *mut c_void, item: *const FmDriveMenuItem) -> FmStatus {
    // SAFETY: as `register_file_menu_item`.
    status(unsafe {
        (|| {
            let (ctx, m) = (context(host), read(item)?);
            if m.drive_kinds & !DRIVE_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let place = Place { targets: MENU_DRIVES, drive_kinds: m.drive_kinds, ..Place::default() };
            menu_item(ctx, m.id, m.command, m.parent, place)
        })()
    })
}

pub(super) unsafe extern "C" fn register_node_menu_item(host: *mut c_void, item: *const FmNodeMenuItem) -> FmStatus {
    // SAFETY: as `register_file_menu_item`.
    status(unsafe {
        (|| {
            let (ctx, m) = (context(host), read(item)?);
            let node_types = texts(m.node_types)?;
            let known = |t: &String| matches!(ctx.registry().get(t), Some(Contribution::NodeType(_)));
            if !node_types.iter().all(known) {
                return Err(FmStatus::NOT_FOUND);
            }
            let place = Place { targets: MENU_NODES, node_types, ..Place::default() };
            menu_item(ctx, m.id, m.command, m.parent, place)
        })()
    })
}

/// Registers a provider of `kind` for files with `extensions`.
///
/// # Safety
/// The strings and the list must be valid for the call.
unsafe fn provider(
    host: *mut c_void,
    kind: u32,
    provider: FmStr,
    title: FmStr,
    extensions: FmStrList,
    folders: u32,
) -> Result<(), FmStatus> {
    // SAFETY: forwarded.
    unsafe {
        let extensions = texts(extensions)?
            .into_iter()
            .map(|e| e.trim_start_matches('.').to_ascii_lowercase())
            .filter(|e| !e.is_empty())
            .collect();
        let provider = Provider {
            id: id(provider)?.to_owned(),
            kind,
            title: text(title)?.to_owned(),
            extensions,
            flags: if folders == 0 { 0 } else { PROVIDE_FOLDERS },
        };
        context(host).contribute(&[], Contribution::Provider(provider))
    }
}

/// # Safety
/// `host` must be the plugin's context and `types` null or valid for the call.
unsafe fn for_types(host: *mut c_void, kind: u32, types: *const FmFileTypes) -> FmStatus {
    // SAFETY: guaranteed by the caller; `size` is checked by `read`.
    status(unsafe {
        (|| {
            let t = read(types)?;
            provider(host, kind, t.id, FmStr::EMPTY, t.extensions, 0)
        })()
    })
}

pub(super) unsafe extern "C" fn register_icon_provider(host: *mut c_void, types: *const FmFileTypes) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract).
    unsafe { for_types(host, PROVIDER_ICON, types) }
}

pub(super) unsafe extern "C" fn register_thumbnail_provider(host: *mut c_void, types: *const FmFileTypes) -> FmStatus {
    // SAFETY: as `register_icon_provider`.
    unsafe { for_types(host, PROVIDER_THUMBNAIL, types) }
}

pub(super) unsafe extern "C" fn register_viewer_provider(host: *mut c_void, types: *const FmFileTypes) -> FmStatus {
    // SAFETY: as `register_icon_provider`.
    unsafe { for_types(host, PROVIDER_VIEWER, types) }
}

pub(super) unsafe extern "C" fn register_preview_provider(
    host: *mut c_void,
    preview: *const FmPreviewProvider,
) -> FmStatus {
    // SAFETY: as `register_icon_provider`; `size` is checked by `read`.
    status(unsafe {
        (|| {
            let p = read(preview)?;
            provider(host, PROVIDER_PREVIEW, p.id, FmStr::EMPTY, p.extensions, p.folders)
        })()
    })
}

pub(super) unsafe extern "C" fn register_properties_provider(
    host: *mut c_void,
    properties: *const FmPropertiesProvider,
) -> FmStatus {
    // SAFETY: as `register_preview_provider`.
    status(unsafe {
        (|| {
            let p = read(properties)?;
            provider(host, PROVIDER_PROPERTIES, p.id, p.title, p.extensions, p.folders)
        })()
    })
}

pub(super) unsafe extern "C" fn set_drive_icon(host: *mut c_void, icon: FmStr, drive_kinds: u32) -> FmStatus {
    if drive_kinds & !DRIVE_ALL != 0 {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: our pointer and a borrowed string (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, icon) = (context(host), id(icon)?);
            if !ctx.registry().is_icon(icon) {
                return Err(FmStatus::NOT_FOUND);
            }
            ctx.act(Action::DriveIcon { icon: icon.to_owned(), drive_kinds });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn register_node_section(host: *mut c_void, section: *const FmNodeSection) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, s) = (context(host), read(section)?);
            let (root, chain) = super::node::address(ctx, &raw const s.node)?;
            let chain: Vec<&str> = chain.iter().map(String::as_str).collect();
            let contribution = Contribution::SidebarSection {
                id: id(s.id)?.to_owned(),
                title: text(s.title)?.to_owned(),
                node: filemar_core::chain::path(&ctx.id, &root, &chain),
            };
            ctx.contribute(&[], contribution)
        })()
    })
}
