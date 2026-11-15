//! UI contributions: buttons, toolbars, menu bar entries, status bar items, and the values of settings.

use super::{context, id, lock, optional_id, read, status, text};
use crate::protocol::{Action, Button, Contribution, StatusItem};
use filemar_plugin_api::abi::{
    FmButton, FmMenuBarItem, FmStatus, FmStatusItem, FmStr, FmStrSink, FmToolbar, MENUBAR_FILE, MENUBAR_HELP,
};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn register_button(host: *mut c_void, button: *const FmButton) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, b) = (context(host), read(button)?);
            let (command, toolbar, icon) = (optional_id(b.command)?, optional_id(b.toolbar)?, optional_id(b.icon)?);
            // A button runs a command, opens a drop-down (API 0.9), or both.
            let menu = super::level::parent(ctx, b.menu)?;
            if command.is_empty() && menu.is_empty() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            {
                let registry = ctx.registry();
                let toolbar_ok =
                    toolbar.is_empty() || matches!(registry.get(toolbar), Some(Contribution::Toolbar { .. }));
                let command_ok = command.is_empty() || registry.is_command(command);
                if !command_ok || !toolbar_ok || !(icon.is_empty() || registry.is_icon(icon)) {
                    return Err(FmStatus::NOT_FOUND);
                }
            }
            let button = Button {
                id: id(b.id)?.to_owned(),
                command: command.to_owned(),
                toolbar: toolbar.to_owned(),
                icon: icon.to_owned(),
                label: text(b.label)?.to_owned(),
                menu: menu.clone(),
            };
            ctx.contribute(&[command, toolbar, &menu], Contribution::Button(button))
        })()
    })
}

pub(super) unsafe extern "C" fn register_toolbar(host: *mut c_void, toolbar: *const FmToolbar) -> FmStatus {
    // SAFETY: as `register_button`.
    status(unsafe {
        (|| {
            let t = read(toolbar)?;
            let contribution = Contribution::Toolbar { id: id(t.id)?.to_owned(), title: text(t.title)?.to_owned() };
            context(host).contribute(&[], contribution)
        })()
    })
}

pub(super) unsafe extern "C" fn register_menu_bar_item(host: *mut c_void, item: *const FmMenuBarItem) -> FmStatus {
    // SAFETY: as `register_button`.
    status(unsafe {
        (|| {
            let (ctx, m) = (context(host), read(item)?);
            if !(MENUBAR_FILE..=MENUBAR_HELP).contains(&m.menu) {
                return Err(FmStatus::UNSUPPORTED);
            }
            let (command, parent) = (id(m.command)?, super::level::parent(ctx, m.parent)?);
            if !ctx.registry().is_command(command) {
                return Err(FmStatus::NOT_FOUND);
            }
            let (item, menu) = (id(m.id)?.to_owned(), m.menu);
            let contribution =
                Contribution::MenuBarItem { id: item, command: command.to_owned(), menu, parent: parent.clone() };
            ctx.contribute(&[command, &parent], contribution)
        })()
    })
}

pub(super) unsafe extern "C" fn register_status_item(host: *mut c_void, item: *const FmStatusItem) -> FmStatus {
    // SAFETY: as `register_button`.
    status(unsafe {
        (|| {
            let (ctx, s) = (context(host), read(item)?);
            let (icon, command) = (optional_id(s.icon)?, optional_id(s.command)?);
            {
                let registry = ctx.registry();
                if !(icon.is_empty() || registry.is_icon(icon)) || !(command.is_empty() || registry.is_command(command))
                {
                    return Err(FmStatus::NOT_FOUND);
                }
            }
            let item = StatusItem {
                id: id(s.id)?.to_owned(),
                text: text(s.text)?.to_owned(),
                tooltip: text(s.tooltip)?.to_owned(),
                icon: icon.to_owned(),
                command: command.to_owned(),
            };
            ctx.contribute(&[command], Contribution::StatusItem(item))
        })()
    })
}

pub(super) unsafe extern "C" fn set_status_item(
    host: *mut c_void,
    item: FmStr,
    new_text: FmStr,
    tooltip: FmStr,
) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    status(unsafe {
        (|| {
            let ctx = context(host);
            let (item, new_text, tooltip) = (text(item)?, text(new_text)?, text(tooltip)?);
            let mut registry = ctx.registry();
            let Some(Contribution::StatusItem(original)) = registry.get_mut(item) else {
                return Err(FmStatus::NOT_FOUND);
            };
            // A later change of language sends the item again: with this text.
            (original.text, original.tooltip) = (new_text.to_owned(), tooltip.to_owned());
            let (id, text, tooltip) = (item.to_owned(), new_text.to_owned(), tooltip.to_owned());
            ctx.act(Action::StatusItem { id, text, tooltip });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn get_setting(
    host: *mut c_void,
    setting: FmStr,
    user: *mut c_void,
    sink: FmStrSink,
) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract); the value is borrowed for the sink call only.
    status(unsafe {
        (|| {
            let ctx = context(host);
            let setting = text(setting)?;
            let value = match lock(&ctx.settings).get(setting) {
                Some(value) => value.clone(),
                None => ctx.registry().setting(setting).ok_or(FmStatus::NOT_FOUND)?.default.clone(),
            };
            sink(user, FmStr::new(&value));
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn set_setting(host: *mut c_void, setting: FmStr, value: FmStr) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    status(unsafe {
        (|| {
            let ctx = context(host);
            let (setting, value) = (text(setting)?, text(value)?);
            if ctx.registry().setting(setting).is_none() {
                return Err(FmStatus::NOT_FOUND);
            }
            lock(&ctx.settings).insert(setting.to_owned(), value.to_owned());
            ctx.act(Action::SetSetting { id: setting.to_owned(), value: value.to_owned() });
            Ok(())
        })()
    })
}
