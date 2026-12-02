//! The views' rows on the settings pages: each registered view with a `SettingsSpec` describes its rows through
//! `SettingsRows`, drawn here with the dialog's [`Rows`]; the dialog names no view.

use super::dialog::SettingsDialog;
use super::rows::Rows;
use filemar_core::settings::Settings;
use filemar_view::registry::registry;
use filemar_view::settings_rows::{SetChoice, SetToggle, SettingsRows};
use gpui::Context;

/// [`Rows`] as the views see them.
struct ViewRows<'r, 'a, 'c, 'w> {
    rows: &'r mut Rows<'a>,
    cx: &'c mut Context<'w, SettingsDialog>,
}

impl SettingsRows for ViewRows<'_, '_, '_, '_> {
    fn section(&mut self, title: &'static str) {
        self.rows.section(title);
    }

    fn help(&mut self, text: &str) {
        self.rows.help(text);
    }

    fn toggle(&mut self, label: &str, help: &str, value: bool, set: SetToggle) {
        self.rows.toggle(label, help, value, move |s: &mut Settings, v| set(&mut s.views, v));
    }

    fn choice(&mut self, label: &str, help: &str, current: Option<usize>, options: &[&str], set: SetChoice) {
        let options: Vec<(usize, &str)> = options.iter().copied().enumerate().collect();
        let value = current.unwrap_or(usize::MAX);
        self.rows.choice(label, help, value, &options, move |s: &mut Settings, ix| set(&mut s.views, ix), self.cx);
    }
}

/// Every view's section of the Special views page.
pub(super) fn pages(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let mut rows = ViewRows { rows: r, cx };
    for spec in registry().specs().iter().filter_map(|v| v.settings.as_ref()) {
        (spec.page)(&mut rows, &s.views);
    }
}

/// Every view's keys on the Keyboard shortcuts page.
pub(super) fn keys(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let mut rows = ViewRows { rows: r, cx };
    for keys in registry().specs().iter().filter_map(|v| v.settings.as_ref()?.keys) {
        keys(&mut rows, &s.views);
    }
}
