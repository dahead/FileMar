//! The views' rows on the settings pages: each registered view with a `SettingsSpec` describes its rows through
//! `SettingsRows`, drawn here with the dialog's [`Rows`]; the dialog names no view.

use super::dialog::SettingsDialog;
use super::rows::{Offer, Rows};
use super::setting_id::{SettingId, ViewPart, ViewSetting};
use crate::app::views::registry;
use filemar_core::settings::{Settings, ViewId};
use filemar_view::settings_rows::{ChoiceOption, SetToggle, SettingsRows};
use gpui::Context;
use std::rc::Rc;

/// [`Rows`] as one view sees them for one part of its rows.
struct ViewRows<'r, 'a, 'c, 'w> {
    rows: &'r mut Rows<'a>,
    cx: &'c mut Context<'w, SettingsDialog>,
    view: ViewId,
    part: ViewPart,
    /// Rows the view described so far.
    row: u16,
}

impl ViewRows<'_, '_, '_, '_> {
    /// The id of the view's next row.
    fn next_id(&mut self) -> SettingId {
        let id = SettingId::View(ViewSetting { view: self.view, part: self.part, row: self.row });
        self.row += 1;
        id
    }
}

impl SettingsRows for ViewRows<'_, '_, '_, '_> {
    fn section(&mut self, title: &'static str) {
        self.rows.section(title);
    }

    fn help(&mut self, text: &str) {
        self.rows.help(text);
    }

    fn toggle(&mut self, label: &str, help: &str, value: bool, set: SetToggle) {
        let id = self.next_id();
        self.rows.toggle(id, label, help, value, move |s: &mut Settings, v| set(&mut s.views, v));
    }

    fn choice(&mut self, label: &str, help: &str, options: Vec<ChoiceOption>) {
        let id = self.next_id();
        let offers = options
            .into_iter()
            .map(|o| {
                let choose = o.choose;
                Offer {
                    label: o.label,
                    chosen: o.chosen,
                    choose: Rc::new(move |s: &mut Settings| choose(&mut s.views)),
                }
            })
            .collect();
        self.rows.choose_from(id, label, help, offers, self.cx);
    }
}

/// Every view's section of the Special views page.
pub(super) fn pages(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    for spec in registry().specs() {
        if let Some(settings) = &spec.settings {
            let mut rows = ViewRows { rows: r, cx, view: spec.id, part: ViewPart::Page, row: 0 };
            (settings.page)(&mut rows, &s.views);
        }
    }
}

/// Every view's keys on the Keyboard shortcuts page.
pub(super) fn keys(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    for spec in registry().specs() {
        if let Some(keys) = spec.settings.as_ref().and_then(|v| v.keys) {
            let mut rows = ViewRows { rows: r, cx, view: spec.id, part: ViewPart::Keys, row: 0 };
            keys(&mut rows, &s.views);
        }
    }
}
