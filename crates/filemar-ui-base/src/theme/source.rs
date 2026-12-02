//! Where the base layers (animation, widgets, palettes) read the settings they follow – the theme and "Reduce
//! motion" – from: the app's settings live in its settings store, a service above them, which installs its reader
//! here once it exists ([`read_settings_with`]). Before that, nothing is read (the default theme, no low frame rate).

use filemar_core::settings::{Settings, Theme};
use gpui::{App, Global};

/// Reads the app's settings, `None` while they do not exist yet.
pub(super) type SettingsReader = for<'a> fn(&'a App) -> Option<&'a Settings>;

struct Source(SettingsReader);

impl Global for Source {}

/// Installs the reader of the app's settings (once, when they are made).
pub fn read_settings_with(reader: SettingsReader, cx: &mut App) {
    cx.set_global(Source(reader));
}

/// The app's settings as they are now; `None` before they exist.
pub fn settings(cx: &App) -> Option<&Settings> {
    (cx.try_global::<Source>()?.0)(cx)
}

/// The theme chosen in the settings (the default before they exist).
pub fn chosen(cx: &App) -> Theme {
    settings(cx).map(|s| s.appearance.theme).unwrap_or_default()
}
