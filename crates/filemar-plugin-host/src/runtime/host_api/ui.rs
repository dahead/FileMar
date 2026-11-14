//! API 0.3's UI contributions: buttons, toolbars, menu bar entries, status bar items, providers, settings (with
//! their values) and dialogs.

use super::{context, id, lock, optional_id, read, status, text, texts};
use crate::protocol::{Action, Button, Contribution, Dialog, Provider, Setting, StatusItem};
use filemar_plugin_api::abi::{
    DIALOG_CHOICE, DIALOG_MESSAGE, FmButton, FmDialog, FmMenuBarItem, FmProvider, FmSetting, FmStatus, FmStatusItem,
    FmStr, FmStrSink, FmToolbar, LOG_ERROR, LOG_WARN, MENUBAR_FILE, MENUBAR_HELP, PROVIDE_FOLDERS, PROVIDER_ICON,
    PROVIDER_PROPERTIES, PROVIDER_VIEWER, SETTING_BOOL, SETTING_CHOICE,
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

pub(super) unsafe extern "C" fn register_provider(host: *mut c_void, provider: *const FmProvider) -> FmStatus {
    // SAFETY: as `register_button`.
    status(unsafe {
        (|| {
            let p = read(provider)?;
            // Virtual folders are not registered as providers; a file's tab is for files only.
            let kind_ok = (PROVIDER_ICON..=PROVIDER_PROPERTIES).contains(&p.kind) || p.kind == PROVIDER_VIEWER;
            let flags_ok = p.flags & !PROVIDE_FOLDERS == 0 && (p.kind != PROVIDER_VIEWER || p.flags == 0);
            if !kind_ok || !flags_ok {
                return Err(FmStatus::UNSUPPORTED);
            }
            let extensions = texts(p.extensions)?
                .into_iter()
                .map(|e| e.trim_start_matches('.').to_ascii_lowercase())
                .filter(|e| !e.is_empty())
                .collect();
            let provider = Provider {
                id: id(p.id)?.to_owned(),
                kind: p.kind,
                title: text(p.title)?.to_owned(),
                extensions,
                flags: p.flags,
                nodes: false,
            };
            context(host).contribute(&[], Contribution::Provider(provider))
        })()
    })
}

pub(super) unsafe extern "C" fn register_setting(host: *mut c_void, setting: *const FmSetting) -> FmStatus {
    // SAFETY: as `register_button`.
    status(unsafe {
        (|| {
            let s = read(setting)?;
            if !(SETTING_BOOL..=SETTING_CHOICE).contains(&s.kind) {
                return Err(FmStatus::UNSUPPORTED);
            }
            let values = texts(s.choices)?;
            let labels = texts(s.choice_labels)?;
            if s.kind == SETTING_CHOICE && (values.is_empty() || !(labels.is_empty() || labels.len() == values.len())) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let choices = values
                .iter()
                .enumerate()
                .map(|(i, v)| (v.clone(), labels.get(i).cloned().unwrap_or_else(|| v.clone())))
                .collect();
            let setting = Setting {
                id: id(s.id)?.to_owned(),
                kind: s.kind,
                title: text(s.title)?.to_owned(),
                description: text(s.description)?.to_owned(),
                default: text(s.default)?.to_owned(),
                choices,
                min: s.min,
                max: s.max,
            };
            context(host).contribute(&[], Contribution::Setting(setting))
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

pub(super) unsafe extern "C" fn show_dialog(host: *mut c_void, dialog: *const FmDialog) -> u64 {
    // SAFETY: our pointer and a struct valid for the call (ABI contract).
    unsafe {
        (|| {
            let (ctx, d) = (context(host), read(dialog)?);
            if !(DIALOG_MESSAGE..=DIALOG_CHOICE).contains(&d.kind) {
                return Err(FmStatus::UNSUPPORTED);
            }
            let choices = texts(d.choices)?;
            if d.kind == DIALOG_CHOICE && choices.is_empty() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let dialog = Dialog {
                kind: d.kind,
                title: text(d.title)?.to_owned(),
                text: text(d.text)?.to_owned(),
                buttons: texts(d.buttons)?,
                value: text(d.value)?.to_owned(),
                placeholder: text(d.placeholder)?.to_owned(),
                selected: d.selected.min(u32::try_from(choices.len().saturating_sub(1)).unwrap_or(0)),
                choices,
                error: matches!(d.level, LOG_ERROR | LOG_WARN),
                fields: Vec::new(),
                keep_open: false,
            };
            let id = ctx.shared.new_id();
            ctx.act(Action::Dialog { id, dialog });
            Ok(id)
        })()
    }
    .unwrap_or(0)
}
