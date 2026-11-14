//! `register_*` of commands, context menu entries, columns, marks and icons.

use super::{context, id, optional_id, read, status, text, texts};
use crate::protocol::{Column, Contribution, FromHost, Icon, Mark};
use filemar_plugin_api::abi::{
    ALIGN_RIGHT, COLUMN_ALL, DRIVE_ALL, FmColumn, FmCommand, FmIcon, FmMark, FmMenuItem, FmStatus, ICON_MAX_SIZE,
    MARK_ALL, MENU_ALL,
};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn register_command(host: *mut c_void, command: *const FmCommand) -> FmStatus {
    // SAFETY: our pointer and a command valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let c = read(command)?;
            let contribution = Contribution::Command {
                id: id(c.id)?.to_owned(),
                title: text(c.title)?.to_owned(),
                description: text(c.description)?.to_owned(),
                shortcut: text(c.shortcut)?.to_owned(),
            };
            context(host).contribute(&[], contribution)
        })()
    })
}

pub(super) unsafe extern "C" fn register_menu_item(host: *mut c_void, item: *const FmMenuItem) -> FmStatus {
    // SAFETY: as `register_command`.
    status(unsafe {
        (|| {
            let (ctx, m) = (context(host), read(item)?);
            if m.targets == 0 {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            if m.targets & !MENU_ALL != 0 || m.drive_kinds & !DRIVE_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let command = id(m.command)?;
            if !ctx.registry().is_command(command) {
                return Err(FmStatus::NOT_FOUND);
            }
            let contribution = Contribution::MenuItem {
                id: id(m.id)?.to_owned(),
                command: command.to_owned(),
                targets: m.targets,
                extensions: texts(m.extensions)?,
                drive_kinds: m.drive_kinds,
                node_types: Vec::new(),
                parent: String::new(),
            };
            ctx.contribute(&[command], contribution)
        })()
    })
}

pub(super) unsafe extern "C" fn register_column(host: *mut c_void, column: *const FmColumn) -> FmStatus {
    // SAFETY: as `register_command`.
    status(unsafe {
        (|| {
            let c = read(column)?;
            if c.align > ALIGN_RIGHT || c.flags & !COLUMN_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let column = Column {
                id: id(c.id)?.to_owned(),
                title: text(c.title)?.to_owned(),
                description: text(c.description)?.to_owned(),
                width: c.width.min(2000),
                align: c.align,
                flags: c.flags,
            };
            context(host).contribute(&[], Contribution::Column(column))
        })()
    })
}

pub(super) unsafe extern "C" fn register_mark(host: *mut c_void, mark: *const FmMark) -> FmStatus {
    // SAFETY: as `register_command`.
    status(unsafe {
        (|| {
            let (ctx, m) = (context(host), read(mark)?);
            if m.flags & !MARK_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let (column, icon, overlay) = (optional_id(m.column)?, optional_id(m.icon)?, optional_id(m.overlay)?);
            {
                let registry = ctx.registry();
                // A mark shows its text in a column, or in a field of API 0.9.
                let shows = matches!(registry.get(column), Some(Contribution::Column(_) | Contribution::Field(_)));
                let column_ok = column.is_empty() || shows;
                let icon_ok = |i: &str| i.is_empty() || registry.is_icon(i);
                if !column_ok || !icon_ok(icon) || !icon_ok(overlay) {
                    return Err(FmStatus::NOT_FOUND);
                }
            }
            let mark = Mark {
                id: id(m.id)?.to_owned(),
                column: column.to_owned(),
                text: text(m.text)?.to_owned(),
                label: text(m.label)?.to_owned(),
                color: m.color,
                color_dark: m.color_dark,
                flags: m.flags,
                icon: icon.to_owned(),
                overlay: overlay.to_owned(),
            };
            ctx.contribute(&[], Contribution::Mark(mark))
        })()
    })
}

pub(super) unsafe extern "C" fn register_icon(host: *mut c_void, icon: *const FmIcon) -> FmStatus {
    // SAFETY: as `register_command`; the pixels are `width * height * 4` bytes (ABI contract).
    status(unsafe {
        (|| {
            let i = read(icon)?;
            let sizes = 1..=ICON_MAX_SIZE;
            if !sizes.contains(&i.width) || !sizes.contains(&i.height) || i.rgba.is_null() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            // A plugin of API 0.9 says which drives an icon stands for with `set_drive_icon`.
            if i.drive_kinds & !DRIVE_ALL != 0 || (i.drive_kinds != 0 && context(host).api_minor() >= 9) {
                return Err(FmStatus::UNSUPPORTED);
            }
            let (ctx, len) = (context(host), i.width as usize * i.height as usize * 4);
            let several = ctx.api_minor() >= 9;
            if i.dark > 1 || (i.dark != 0 && !several) {
                return Err(FmStatus::UNSUPPORTED);
            }
            let icon = Icon {
                id: id(i.id)?.to_owned(),
                width: i.width,
                height: i.height,
                rgba: std::slice::from_raw_parts(i.rgba, len).to_vec(),
                drive_kinds: i.drive_kinds,
                dark: i.dark != 0,
                only: !several,
            };
            // One more image of an icon the plugin has (API 0.9).
            if several && ctx.registry().is_icon(&icon.id) {
                ctx.send(FromHost::Contribute { plugin: ctx.plugin, contribution: Contribution::Icon(icon) });
                return Ok(());
            }
            ctx.contribute(&[], Contribution::Icon(icon))
        })()
    })
}
