//! [`Host`]'s UI contributions of API 0.3: buttons, toolbars, menu bar entries, status bar items, providers,
//! settings and dialogs.

use super::form::RawFields;
use super::{
    Button, Dialog, DialogId, Error, Host, MenuBarItem, Provider, Setting, SettingKind, StatusItem, Toolbar, check,
    string_sink, strs,
};
use crate::abi::{
    self, FmButton, FmDialog, FmMenuBarItem, FmProvider, FmSetting, FmStatus, FmStatusItem, FmStr, FmStrList, FmToolbar,
};

impl Host {
    /// Adds a button that runs one of the plugin's commands (command bar or one of its toolbars).
    pub fn register_button(&self, button: &Button<'_>) -> Result<(), Error> {
        let raw = FmButton {
            size: size_of::<FmButton>(),
            id: FmStr::new(button.id),
            command: FmStr::new(button.command),
            toolbar: FmStr::new(button.toolbar),
            icon: FmStr::new(button.icon),
            label: FmStr::new(button.label),
        };
        // SAFETY: valid table; `raw` and its strings live for the call.
        check(unsafe { (self.api.register_button)(self.api.host, &raw) })
    }

    /// Adds a toolbar of the plugin's own below the command bar (its buttons name it in [`Button::toolbar`]).
    pub fn register_toolbar(&self, toolbar: &Toolbar<'_>) -> Result<(), Error> {
        let raw =
            FmToolbar { size: size_of::<FmToolbar>(), id: FmStr::new(toolbar.id), title: FmStr::new(toolbar.title) };
        // SAFETY: as `register_button`.
        check(unsafe { (self.api.register_toolbar)(self.api.host, &raw) })
    }

    /// Adds an entry that runs one of the plugin's commands to a menu of the menu bar.
    pub fn register_menu_bar_item(&self, item: &MenuBarItem<'_>) -> Result<(), Error> {
        let raw = FmMenuBarItem {
            size: size_of::<FmMenuBarItem>(),
            id: FmStr::new(item.id),
            command: FmStr::new(item.command),
            menu: item.menu as u32,
        };
        // SAFETY: as `register_button`.
        check(unsafe { (self.api.register_menu_bar_item)(self.api.host, &raw) })
    }

    /// Adds an item to the status bar of every window.
    pub fn register_status_item(&self, item: &StatusItem<'_>) -> Result<(), Error> {
        let raw = FmStatusItem {
            size: size_of::<FmStatusItem>(),
            id: FmStr::new(item.id),
            text: FmStr::new(item.text),
            tooltip: FmStr::new(item.tooltip),
            icon: FmStr::new(item.icon),
            command: FmStr::new(item.command),
        };
        // SAFETY: as `register_button`.
        check(unsafe { (self.api.register_status_item)(self.api.host, &raw) })
    }

    /// Changes the text and tooltip of a status bar item.
    pub fn set_status_item(&self, id: &str, text: &str, tooltip: &str) -> Result<(), Error> {
        let (id, text, tooltip) = (FmStr::new(id), FmStr::new(text), FmStr::new(tooltip));
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe { (self.api.set_status_item)(self.api.host, id, text, tooltip) })
    }

    /// Adds a provider of icons, thumbnails, previews or properties; [`crate::Plugin::provide`] answers it.
    pub fn register_provider(&self, provider: &Provider<'_>) -> Result<(), Error> {
        let extensions = strs(provider.extensions);
        let raw = FmProvider {
            size: size_of::<FmProvider>(),
            id: FmStr::new(provider.id),
            kind: provider.kind as u32,
            title: FmStr::new(provider.title),
            extensions: FmStrList::new(&extensions),
            flags: if provider.folders { abi::PROVIDE_FOLDERS } else { 0 },
        };
        // SAFETY: valid table; `raw`, `extensions` and the strings live for the call.
        check(unsafe { (self.api.register_provider)(self.api.host, &raw) })
    }

    /// Adds a setting to the plugin's settings page.
    pub fn register_setting(&self, setting: &Setting<'_>) -> Result<(), Error> {
        let (kind, min, max, choices) = match setting.kind {
            SettingKind::Bool => (abi::SETTING_BOOL, 0.0, 0.0, &[][..]),
            SettingKind::Text => (abi::SETTING_TEXT, 0.0, 0.0, &[][..]),
            SettingKind::Number { min, max } => (abi::SETTING_NUMBER, min, max, &[][..]),
            SettingKind::Choice(choices) => (abi::SETTING_CHOICE, 0.0, 0.0, choices),
        };
        let values: Vec<FmStr> = choices.iter().map(|(v, _)| FmStr::new(v)).collect();
        let labels: Vec<FmStr> = choices.iter().map(|(_, l)| FmStr::new(l)).collect();
        let raw = FmSetting {
            size: size_of::<FmSetting>(),
            id: FmStr::new(setting.id),
            kind,
            title: FmStr::new(setting.title),
            description: FmStr::new(setting.description),
            default: FmStr::new(setting.default),
            choices: FmStrList::new(&values),
            choice_labels: FmStrList::new(&labels),
            min,
            max,
        };
        // SAFETY: valid table; `raw`, both lists and the strings live for the call.
        check(unsafe { (self.api.register_setting)(self.api.host, &raw) })
    }

    /// The value of one of the plugin's settings (its default until the user changed it).
    pub fn setting(&self, id: &str) -> Result<String, Error> {
        let mut out: Option<String> = None;
        // SAFETY: valid table; `out` outlives the call and is what `string_sink` writes to.
        let status =
            unsafe { (self.api.get_setting)(self.api.host, FmStr::new(id), (&raw mut out).cast(), string_sink) };
        check(status)?;
        out.ok_or(Error(FmStatus::FAILED))
    }

    /// A check box setting.
    pub fn setting_bool(&self, id: &str) -> bool {
        self.setting(id).is_ok_and(|v| v == "true")
    }

    /// Changes one of the plugin's settings (filemar stores it).
    pub fn set_setting(&self, id: &str, value: &str) -> Result<(), Error> {
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe { (self.api.set_setting)(self.api.host, FmStr::new(id), FmStr::new(value)) })
    }

    /// Shows a dialog in the window the user works in; the answer comes as [`crate::Event::Dialog`] with the
    /// returned id.
    pub fn show_dialog(&self, dialog: &Dialog<'_>) -> Result<DialogId, Error> {
        let (mut form, mut flags): (&[crate::FormField<'_>], u32) = (&[], 0);
        let (kind, title, text, buttons, value, placeholder, choices, selected, level) = match *dialog {
            Dialog::Message { title, text, error } => {
                let level = if error { abi::LOG_ERROR } else { abi::LOG_INFO };
                (abi::DIALOG_MESSAGE, title, text, &[][..], "", "", &[][..], 0, level)
            }
            Dialog::Question { title, text, buttons } => {
                (abi::DIALOG_QUESTION, title, text, buttons, "", "", &[][..], 0, abi::LOG_INFO)
            }
            Dialog::Input { title, text, value, placeholder } => {
                (abi::DIALOG_INPUT, title, text, &[][..], value, placeholder, &[][..], 0, abi::LOG_INFO)
            }
            Dialog::Choice { title, text, choices, selected } => {
                (abi::DIALOG_CHOICE, title, text, &[][..], "", "", choices, selected, abi::LOG_INFO)
            }
            Dialog::Form { title, text, fields, buttons, keep_open } => {
                form = fields;
                flags = if keep_open { abi::DIALOG_KEEP_OPEN } else { 0 };
                (abi::DIALOG_FORM, title, text, buttons, "", "", &[][..], 0, abi::LOG_INFO)
            }
        };
        let (buttons, choices, fields) = (strs(buttons), strs(choices), RawFields::new(form));
        let raw = FmDialog {
            size: size_of::<FmDialog>(),
            kind,
            title: FmStr::new(title),
            text: FmStr::new(text),
            buttons: FmStrList::new(&buttons),
            value: FmStr::new(value),
            placeholder: FmStr::new(placeholder),
            choices: FmStrList::new(&choices),
            selected: u32::try_from(selected).unwrap_or(0),
            level,
            fields: fields.fields.as_ptr(),
            field_count: fields.fields.len(),
            flags,
        };
        // SAFETY: valid table; `raw`, the lists, the fields and the strings live for the call.
        let id = unsafe { (self.api.show_dialog)(self.api.host, &raw) };
        if id == 0 { Err(Error(FmStatus::FAILED)) } else { Ok(DialogId(id)) }
    }
}
