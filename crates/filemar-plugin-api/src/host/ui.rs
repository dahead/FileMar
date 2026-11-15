//! [`Host`]'s UI contributions: buttons, toolbars, status bar items, and the values of the plugin's settings.
//! Dialogs and the settings' descriptions are in [`super::form`], menu entries in [`super::per_place`].

use super::{Button, Error, Host, StatusItem, Toolbar, check, string_sink};
use crate::abi::{FmButton, FmStatus, FmStatusItem, FmStr, FmToolbar};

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
            menu: FmStr::new(button.menu),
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
}
