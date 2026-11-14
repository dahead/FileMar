//! Events filemar sends the plugins (API 0.3): ended file operations, the theme and language, selection and tab
//! changes of the windows, cancelled progress cards, changed settings and the exit. Frequent events (folders,
//! selection, tabs) only go to the plugins that subscribed to them; theme, language and exit go to every plugin,
//! so the host keeps them up to date.

use crate::shared::Shared;
use crate::theme::Palette;
use filemar_plugin_api::abi::{APP_EXITING, EVENT_OPERATION_PROGRESS, EVENT_SELECTION, EVENT_TAB};
use filemar_plugin_host::client::{Event, Theme};
use gpui::{App, BorrowAppContext as _, Rgba};

/// Hands the plugins the progress of their running file operations (to those subscribed) and the results of those
/// that ended (called after every poll of the operations). `OPF_SELECT` selects the results; lists showing the
/// trash read it again (restoring, emptying and trashing change it).
pub fn operations_ended(cx: &mut App) {
    use crate::ops::Operations;
    let Some(ops) = cx.try_global::<Operations>() else { return };
    if ops.plugin_results.is_empty() && ops.plugin_progress.is_empty() {
        return;
    }
    let (ended, progress) = cx.update_global::<Operations, _>(|ops, _| {
        (std::mem::take(&mut ops.plugin_results), std::mem::take(&mut ops.plugin_progress))
    });
    let plugins = &Shared::get(cx).plugins;
    for (plugin, event) in progress {
        if plugins.view.subscribers(EVENT_OPERATION_PROGRESS).any(|p| p == plugin) {
            plugins.send_event(&plugin, event);
        }
    }
    if ended.is_empty() {
        return;
    }
    let mut selects = Vec::new();
    for ended in ended {
        let (owner, result, text) = (ended.owner, ended.result, ended.text);
        plugins.send_event(&owner.plugin, Event::Operation { id: owner.id, result, text });
        if let Some(list) = owner.select.filter(|_| !ended.paths.is_empty()) {
            selects.push((list, ended.paths));
        }
    }
    let trash = std::path::Path::new(filemar_core::virtual_folder::TRASH);
    super::pump::refresh_everywhere(&|p| p == trash, cx);
    for (list, paths) in selects {
        super::select::select_results(&list, paths, cx);
    }
}

fn argb(c: Rgba) -> u32 {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    channel(c.a) << 24 | channel(c.r) << 16 | channel(c.g) << 8 | channel(c.b)
}

/// The theme for the plugins from a window's palette.
pub fn theme_of(p: &Palette) -> Theme {
    use crate::widgets::controls::{error_color, good_color, warn_color};
    Theme {
        dark: p.dark,
        window: argb(p.window),
        content: argb(p.content),
        layer: argb(p.layer),
        text: argb(p.text),
        text_secondary: argb(p.text_secondary),
        accent: argb(p.accent),
        divider: argb(p.divider),
        error: argb(error_color(p)),
        warning: argb(warn_color(p)),
        success: argb(good_color(p)),
    }
}

/// A window drew with palette `p`: when the theme changed, the plugins learn it (deferred, not while drawing).
pub fn check_theme(p: &Palette, cx: &mut App) {
    let theme = theme_of(p);
    if Shared::get(cx).plugins.theme == theme {
        return;
    }
    cx.defer(move |cx| {
        cx.update_global::<Shared, _>(|s, _| {
            if s.plugins.theme != theme {
                s.plugins.theme = theme;
                if let Some(host) = s.plugins.host() {
                    host.set_theme(theme);
                }
            }
        });
    });
}

impl super::Plugins {
    /// filemar's language may have changed (settings saved): the plugins learn it.
    pub fn check_language(&mut self) {
        let language = filemar_core::i18n::language().code();
        if self.language != language {
            self.language = language.to_owned();
            if let Some(host) = &self.host {
                host.set_language(self.language.clone());
            }
        }
    }

    /// Whether some plugin wants selection or tab events.
    pub fn wants_view_events(&self) -> bool {
        self.view.subscribers(EVENT_SELECTION | EVENT_TAB).next().is_some()
    }

    /// The selection of a list changed (it rests now); `event` is an [`Event::Selection`].
    pub fn selection_changed(&self, event: &Event) {
        for plugin in self.view.subscribers(EVENT_SELECTION) {
            self.send_event(plugin, event.clone());
        }
    }

    /// Adds `text` to the log of every plugin subscribed to `events`.
    pub fn log_subscribers(&self, events: u32, level: filemar_plugin_host::client::LogLevel, text: &str) {
        for plugin in self.view.subscribers(events) {
            self.push_log(plugin.to_owned(), level, text.to_owned());
        }
    }

    /// Window `window` shows another tab.
    pub fn tab_changed(&self, window: &str, tab: u64, folder: &str) {
        for plugin in self.view.subscribers(EVENT_TAB) {
            self.send_event(plugin, Event::Tab { window: window.to_owned(), tab, folder: folder.to_owned() });
        }
    }

    /// The user pressed Cancel on a progress card.
    pub fn cancel_progress(&mut self, plugin: &str, id: u64) {
        if !self.notes.cancel(plugin, id) {
            return;
        }
        // A wait for a plugin's answer is filemar's own: the waiting worker gives it up.
        if plugin == super::waits::KEY {
            super::waits::cancel(id);
        } else {
            self.send_event(plugin, Event::ProgressCancelled(id));
        }
    }

    /// The user paused or resumed an operation on a plugin's nodes (its card): the worker waiting for it tells
    /// the plugin.
    pub fn pause_operation(&mut self, id: u64, paused: bool) {
        if self.notes.pause(super::waits::KEY, id, paused) {
            super::waits::pause(id, paused);
        }
    }

    /// The user changed a setting on a plugin's page (the caller saves the settings).
    pub fn setting_changed(&self, plugin: &str, id: &str, value: &str) {
        if let Some(host) = &self.host {
            host.set_setting(plugin, id.to_owned(), value.to_owned());
        }
    }

    /// filemar is about to exit: the plugins hear it, then the host shuts them down (waits a moment for that).
    pub fn exiting(&mut self) {
        if let Some(host) = self.host.take() {
            host.broadcast(Event::App(APP_EXITING));
            host.shutdown(std::time::Duration::from_secs(3));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_become_argb() {
        assert_eq!(argb(gpui::rgb(0x336699)), 0xFF33_6699);
        assert_eq!(argb(Rgba { r: 1.0, g: 0.0, b: 0.0, a: 0.0 }), 0x00FF_0000);
    }
}
