//! `register_*`: contributions a plugin adds (commands, context menu entries, columns, marks, icons).

use super::{context, id, read_sized, status, text};
use crate::protocol::{Column, Contribution, FromHost, Icon, Mark};
use filemar_plugin_api::abi::{
    ALIGN_RIGHT, DRIVE_ALL, FmColumn, FmCommand, FmIcon, FmMark, FmMenuItem, FmStatus, ICON_MAX_SIZE, MARK_ALL,
    MENU_ALL, MENU_ITEM_SIZE_0_1,
};
use std::ffi::c_void;

/// Which set of the registry an id goes into.
#[derive(Clone, Copy)]
enum Kind {
    Command,
    Column,
    Other,
}

/// Records `contribution` under its id and sends it; fails if the id is taken.
fn add(ctx: &super::HostContext, kind: Kind, contribution: Contribution) -> Result<(), FmStatus> {
    let mut registry = ctx.registry();
    let id = contribution.id().to_owned();
    if registry.contains(&id) {
        return Err(FmStatus::DUPLICATE_ID);
    }
    match kind {
        Kind::Command => registry.commands.insert(id),
        Kind::Column => registry.columns.insert(id),
        Kind::Other => registry.others.insert(id),
    };
    // Sent while holding the lock, so a racing `unregister` cannot overtake it.
    ctx.send(FromHost::Contribute { plugin: ctx.plugin, contribution });
    Ok(())
}

pub(super) unsafe extern "C" fn register_command(host: *mut c_void, command: *const FmCommand) -> FmStatus {
    // SAFETY: our pointer and a command valid for the call (ABI contract); `size` is checked by `read_sized`.
    status(unsafe {
        (|| {
            let c = read_sized(command, size_of::<FmCommand>())?;
            let contribution = Contribution::Command {
                id: id(c.id)?.to_owned(),
                title: text(c.title)?.to_owned(),
                description: text(c.description)?.to_owned(),
                shortcut: text(c.shortcut)?.to_owned(),
            };
            add(context(host), Kind::Command, contribution)
        })()
    })
}

pub(super) unsafe extern "C" fn register_menu_item(host: *mut c_void, item: *const FmMenuItem) -> FmStatus {
    // SAFETY: as `register_command`; a 0.1 item ends before `drive_kinds`, which reads as 0.
    status(unsafe {
        (|| {
            let (ctx, m) = (context(host), read_sized(item, MENU_ITEM_SIZE_0_1)?);
            if m.targets == 0 {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            if m.targets & !MENU_ALL != 0 || m.drive_kinds & !DRIVE_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let item_id = id(m.id)?;
            let command = id(m.command)?;
            let extensions =
                m.extensions.as_slice().iter().map(|&e| text(e).map(str::to_owned)).collect::<Result<_, _>>()?;
            let mut registry = ctx.registry();
            if registry.contains(item_id) {
                return Err(FmStatus::DUPLICATE_ID);
            }
            if !registry.commands.contains(command) {
                return Err(FmStatus::NOT_FOUND);
            }
            registry.menu_items.insert(item_id.to_owned(), command.to_owned());
            ctx.send(FromHost::Contribute {
                plugin: ctx.plugin,
                contribution: Contribution::MenuItem {
                    id: item_id.to_owned(),
                    command: command.to_owned(),
                    targets: m.targets,
                    extensions,
                    drive_kinds: m.drive_kinds,
                },
            });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn register_column(host: *mut c_void, column: *const FmColumn) -> FmStatus {
    // SAFETY: as `register_command`.
    status(unsafe {
        (|| {
            let c = read_sized(column, size_of::<FmColumn>())?;
            if c.align > ALIGN_RIGHT {
                return Err(FmStatus::UNSUPPORTED);
            }
            let column = Column {
                id: id(c.id)?.to_owned(),
                title: text(c.title)?.to_owned(),
                description: text(c.description)?.to_owned(),
                width: c.width.min(2000),
                align: c.align,
            };
            add(context(host), Kind::Column, Contribution::Column(column))
        })()
    })
}

pub(super) unsafe extern "C" fn register_mark(host: *mut c_void, mark: *const FmMark) -> FmStatus {
    // SAFETY: as `register_command`.
    status(unsafe {
        (|| {
            let (ctx, m) = (context(host), read_sized(mark, size_of::<FmMark>())?);
            if m.flags & !MARK_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let column = text(m.column)?;
            if !column.is_empty() && !ctx.registry().columns.contains(column) {
                return Err(FmStatus::NOT_FOUND);
            }
            let mark = Mark {
                id: id(m.id)?.to_owned(),
                column: column.to_owned(),
                text: text(m.text)?.to_owned(),
                label: text(m.label)?.to_owned(),
                color: m.color,
                color_dark: m.color_dark,
                flags: m.flags,
            };
            add(ctx, Kind::Other, Contribution::Mark(mark))
        })()
    })
}

pub(super) unsafe extern "C" fn register_icon(host: *mut c_void, icon: *const FmIcon) -> FmStatus {
    // SAFETY: as `register_command`; the pixels are `width * height * 4` bytes (ABI contract), checked for size.
    status(unsafe {
        (|| {
            let i = read_sized(icon, size_of::<FmIcon>())?;
            let sizes = 1..=ICON_MAX_SIZE;
            if !sizes.contains(&i.width) || !sizes.contains(&i.height) || i.rgba.is_null() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            if i.drive_kinds & !DRIVE_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let len = i.width as usize * i.height as usize * 4;
            let icon = Icon {
                id: id(i.id)?.to_owned(),
                width: i.width,
                height: i.height,
                rgba: std::slice::from_raw_parts(i.rgba, len).to_vec(),
                drive_kinds: i.drive_kinds,
            };
            add(context(host), Kind::Other, Contribution::Icon(icon))
        })()
    })
}
