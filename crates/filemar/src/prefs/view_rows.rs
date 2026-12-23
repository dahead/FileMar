//! The views' rows on the settings pages: each registered view with a `SettingsSpec` describes its rows through
//! `SettingsRows`, drawn here with the dialog's [`Rows`]; the dialog names no view.

use super::dialog::SettingsDialog;
use super::parts::fields::{ViewSlider, ViewSliders};
use super::rows::{Offer, Rows};
use super::setting_id::{SettingId, ViewPart, ViewSetting};
use crate::app::view_host::HOST;
use crate::app::views::registry;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::small_button;
use crate::widgets::slider::{SliderEvent, Stop, Stops};
use filemar_core::settings::{Settings, ViewId};
use filemar_fs::path::LocalPath;
use filemar_i18n::t;
use filemar_view::settings_rows::{
    AddFolder, ChoiceOption, FolderFacts, ListedFolder, SetChoice, SetToggle, SettingsRows,
};
use filemar_view::view_host::ViewHost as _;
use gpui::{App, AppContext as _, Context, ElementId, PathPromptOptions, StatefulInteractiveElement as _};
use std::rc::Rc;
use std::sync::Arc;

/// [`Rows`] as one view sees them for one part of its rows.
struct ViewRows<'r, 'a, 'c, 'w> {
    rows: &'r mut Rows<'a>,
    sliders: &'r mut ViewSliders,
    cx: &'c mut Context<'w, SettingsDialog>,
    view: ViewId,
    part: ViewPart,
    /// Rows the view described so far.
    row: u16,
}

impl ViewRows<'_, '_, '_, '_> {
    /// The view's next row.
    fn next_setting(&mut self) -> ViewSetting {
        let setting = ViewSetting { view: self.view, part: self.part, row: self.row };
        self.row += 1;
        setting
    }

    fn next_id(&mut self) -> SettingId {
        SettingId::View(self.next_setting())
    }
}

impl SettingsRows for ViewRows<'_, '_, '_, '_> {
    fn section(&mut self, title: &'static str) {
        self.rows.section(title);
    }

    fn help(&mut self, text: &str) {
        // While searching only a line that matches, like every other row.
        if self.rows.visible(&[text]) {
            self.rows.help(text);
        }
    }

    fn toggle(&mut self, label: &str, help: &str, value: bool, set: SetToggle) {
        let id = self.next_id();
        self.rows.toggle(id, label, help, value, move |s: &mut Settings, v| set(&mut s.views, v));
    }

    fn choices(&mut self, label: &str, help: &str, drop_downs: Vec<Vec<ChoiceOption>>) {
        let offer = |o: ChoiceOption| {
            let choose = o.choose;
            Offer { label: o.label, chosen: o.chosen, choose: Rc::new(move |s: &mut Settings| choose(&mut s.views)) }
        };
        let drop_downs =
            drop_downs.into_iter().map(|options| (self.next_id(), options.into_iter().map(offer).collect())).collect();
        self.rows.choose_from_each(label, help, drop_downs, self.cx);
    }

    fn slider(&mut self, label: &str, help: &str, options: Vec<ChoiceOption>) {
        let setting = self.next_setting();
        let at = options.iter().position(|option| option.chosen).unwrap_or(0);
        let stops = options.into_iter().map(|option| Stop { value: option.choose, text: option.label }).collect();
        let Some(stops) = Stops::new(stops, at) else { return };
        if !self.rows.visible(&[label, help]) {
            return;
        }
        let slider = match self.sliders.find(setting) {
            Some(slider) => {
                slider.update(self.cx, |slider, cx| slider.follow(stops, cx));
                slider.clone()
            }
            None => {
                let slider = self.cx.new(|cx| ViewSlider::between(stops, cx));
                let stores = self.cx.subscribe(&slider, |_, _, event: &SliderEvent<SetChoice>, cx| {
                    if let SliderEvent::Committed(choose) = event {
                        SettingsStore::update(cx, |s| choose(&mut s.views));
                    }
                });
                self.sliders.add(setting, slider.clone(), stores);
                slider
            }
        };
        self.rows.setting(label, help, slider);
    }

    fn folders(&mut self, label: &str, help: &str, folders: Vec<ListedFolder>, add: AddFolder) {
        let id = self.next_id();
        let names: Vec<String> = folders.iter().map(|folder| folder.path.as_path().display().to_string()).collect();
        let mut texts = vec![label, help];
        texts.extend(names.iter().map(String::as_str));
        if !self.rows.visible(&texts) {
            return;
        }
        let p = self.rows.p();
        let add = small_button(id, t("prefs.add_folder"), true, p).on_click(move |_, _, cx| add_folder(&add, cx));
        self.rows.setting(label, help, add);
        for (index, (name, folder)) in names.into_iter().zip(folders).enumerate() {
            let remove = folder.remove;
            let id = ElementId::NamedChild(Arc::new(id.into()), format!("remove-{index}").into());
            let remove = small_button(id, t("prefs.remove"), true, p)
                .on_click(move |_, _, cx| SettingsStore::update(cx, |s| remove(&mut s.views)));
            self.rows.setting_under(&name, "", remove);
        }
    }

    fn folder_facts(&self) -> FolderFacts {
        FolderFacts { home: HOST.home(self.cx), case: HOST.path_case() }
    }
}

/// Lets the user choose a folder, which `add` stores.
fn add_folder(add: &AddFolder, cx: &mut App) {
    let prompt = Some(t("ops.choose_folder").into());
    let chosen = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt });
    let add = add.clone();
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(folders))) = chosen.await else { return };
        cx.update(|cx| {
            SettingsStore::update(cx, |s| {
                folders.into_iter().for_each(|folder| add(&mut s.views, LocalPath::from_system(folder)));
            });
        });
    })
    .detach();
}

/// Every view's section of the Special views page.
pub(super) fn pages(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    let sliders = &mut d.parts_mut().fields.view_sliders;
    for spec in registry().specs() {
        if let Some(settings) = &spec.settings {
            let mut rows =
                ViewRows { rows: r, sliders: &mut *sliders, cx, view: spec.id, part: ViewPart::Page, row: 0 };
            (settings.page)(&mut rows, &s.views);
        }
    }
}

/// Every view's keys on the Keyboard shortcuts page.
pub(super) fn keys(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    let sliders = &mut d.parts_mut().fields.view_sliders;
    for spec in registry().specs() {
        if let Some(keys) = spec.settings.as_ref().and_then(|v| v.keys) {
            let mut rows =
                ViewRows { rows: r, sliders: &mut *sliders, cx, view: spec.id, part: ViewPart::Keys, row: 0 };
            keys(&mut rows, &s.views);
        }
    }
}
