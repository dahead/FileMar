//! A plugin's settings page (Settings → Plugins → the plugin → Settings …): the settings it registered, drawn by
//! filemar – check boxes, text and number fields, drop-downs. Values are stored in filemar's settings and handed
//! to the plugin when they change (a text field when it loses the focus or Enter is pressed).

use super::SettingsDialog;
use super::rows::Rows;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::controls::{error_color, help_text, label_column, link};
use crate::widgets::dropdown::{choice_entries, dropdown};
use crate::widgets::{InputEvent, TextInput, checkbox, text_field};
use filemar_core::i18n::t;
use filemar_core::tf;

use filemar_plugin_host::client::Setting;
use filemar_plugin_host::protocol::kinds::{SETTING_BOOL, SETTING_CHOICE, SETTING_NUMBER};
use gpui::{
    App, AppContext as _, BorrowAppContext as _, Context, Entity, FontWeight, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use std::collections::HashMap;

/// The text and number fields of the shown plugin's page, by setting id, and why a value was refused.
#[derive(Default)]
pub struct SettingFields {
    plugin: String,
    fields: HashMap<String, (Entity<TextInput>, Subscription)>,
    errors: HashMap<String, String>,
}

/// Stores `value` of `plugin`'s setting `id` and tells the plugin (when it changed).
fn set(plugin: &str, id: &str, value: &str, cx: &mut App) {
    cx.update_global::<Shared, _>(|s, _| {
        // Leaving a field that was not changed changes nothing (its default stays a default).
        let current = s.plugins.settings.of(plugin).find(|d| d.id == id);
        let unchanged = current.is_some_and(|d| crate::plugins::settings::value(&s.settings, plugin, d) == value);
        if !unchanged && crate::plugins::settings::store(&mut s.settings, plugin, id, value) {
            s.save_settings();
            s.plugins.setting_changed(plugin, id, value);
        }
    });
    cx.refresh_windows();
}

/// Why `text` is no value of number setting `s`; `None`: it is one.
fn number_error(s: &Setting, text: &str) -> Option<String> {
    let Ok(n) = text.trim().parse::<f64>() else { return Some(t("Enter a number.").to_owned()) };
    let ranged = s.min != 0.0 || s.max != 0.0;
    (ranged && !(s.min..=s.max).contains(&n)).then(|| tf!("Enter a number from {} to {}.", s.min, s.max))
}

impl SettingFields {
    fn field(
        &mut self,
        plugin: &str,
        s: &Setting,
        value: &str,
        window: &mut Window,
        cx: &mut Context<SettingsDialog>,
    ) -> Entity<TextInput> {
        if self.plugin != plugin {
            *self = SettingFields { plugin: plugin.to_owned(), ..SettingFields::default() };
        }
        if let Some((field, _)) = self.fields.get(&s.id) {
            return field.clone();
        }
        let field = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_text(value, cx);
            input
        });
        let (plugin, setting) = (plugin.to_owned(), s.clone());
        let sub = cx.subscribe(&field, move |d: &mut SettingsDialog, field, e: &InputEvent, cx| match e {
            InputEvent::Submit | InputEvent::Blur => {
                let text = field.read(cx).text().to_owned();
                let error = (setting.kind == SETTING_NUMBER).then(|| number_error(&setting, &text)).flatten();
                match error {
                    Some(error) => drop(d.plugins.fields.errors.insert(setting.id.clone(), error)),
                    None => {
                        d.plugins.fields.errors.remove(&setting.id);
                        set(&plugin, &setting.id, text.trim(), cx);
                    }
                }
                cx.notify();
            }
            InputEvent::Cancel => cx.emit(super::SettingsEvent::Close),
            _ => {}
        });
        self.fields.insert(s.id.clone(), (field.clone(), sub));
        field
    }
}

/// The settings page of `plugin`.
pub fn page(d: &mut SettingsDialog, r: &mut Rows, plugin: &str, window: &mut Window, cx: &mut Context<SettingsDialog>) {
    let p = r.p;
    let name = Shared::get(cx).plugins.name(plugin);
    let back =
        link("plugin-settings-back", format!("‹  {}", t("All plugins")), p).on_click(cx.listener(|d, _, _, cx| {
            d.plugins.settings_of = None;
            cx.notify();
        }));
    r.add(div().pt(px(4.0)).child(back));
    r.add(div().pt(px(8.0)).font_weight(FontWeight::SEMIBOLD).text_size(px(m::FONT_HEADING - 4.0)).child(name));
    r.section(t("Settings"));
    let settings: Vec<Setting> = Shared::get(cx).plugins.settings.of(plugin).cloned().collect();
    if settings.is_empty() {
        r.add(help_text(t("This plugin has no settings (it is not running)."), p));
        return;
    }
    for s in &settings {
        let value = crate::plugins::settings::value(&Shared::get(cx).settings, plugin, s).to_owned();
        let label: SharedString = s.title.clone().into();
        match s.kind {
            SETTING_BOOL => {
                let on = value == "true";
                let (plugin, id) = (plugin.to_owned(), s.id.clone());
                let id_key = SharedString::from(format!("plugin-setting-{}", s.id));
                r.add(checkbox(id_key, on, label, p).on_click(move |_, _, cx| {
                    set(&plugin, &id, if on { "false" } else { "true" }, cx);
                }));
                r.help(&s.description);
            }
            SETTING_CHOICE => {
                let options: Vec<(usize, SharedString)> =
                    s.choices.iter().enumerate().map(|(i, (_, l))| (i, SharedString::from(l.clone()))).collect();
                let current = s.choices.iter().position(|(v, _)| *v == value).unwrap_or(0);
                let shown = options.get(current).map(|(_, l)| l.clone()).unwrap_or_default();
                let (plugin, id, values) =
                    (plugin.to_owned(), s.id.clone(), s.choices.iter().map(|(v, _)| v.clone()).collect::<Vec<_>>());
                let control = dropdown(
                    &r.menus,
                    format!("plugin-setting-{}", s.id),
                    shown,
                    m::SETTINGS_CHOICE_WIDTH,
                    p,
                    |d: &mut SettingsDialog| &mut d.menus,
                    move |_| {
                        let (plugin, id, values) = (plugin.clone(), id.clone(), values.clone());
                        choice_entries(&options, current, move |i, _, cx| set(&plugin, &id, &values[i], cx))
                    },
                    cx,
                );
                r.labeled(&s.title, control);
                r.help_at(&s.description, 0.0);
            }
            _ => {
                let field = d.plugins.fields.field(plugin, s, &value, window, cx);
                let field = div().w(px(m::SETTINGS_CHOICE_WIDTH)).child(text_field(&field, p, window, cx));
                r.add(
                    div()
                        .flex()
                        .items_center()
                        .child(label_column(s.title.clone(), m::SETTINGS_LABEL_WIDTH))
                        .child(field),
                );
                if let Some(error) = d.plugins.fields.errors.get(&s.id) {
                    r.add(help_text(error.clone(), p).text_color(error_color(p)));
                }
                r.help_at(&s.description, 0.0);
            }
        }
    }
}
