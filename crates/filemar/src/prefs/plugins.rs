//! Plugins page: "Add plugin …" (a plugin's ZIP or `plugin.toml`, chosen in the system's file dialog; an offer card
//! shows who made it and warns that it runs with the user's rights before anything is installed), "Check for
//! updates", then one row per installed plugin with an on/off check box, its version and state, and an update
//! button when a newer version was found; a click opens its details ([`super::plugin_details`]).

use super::rows::{Rows, update_settings};
use super::{Msg, SettingsDialog, plugin_details};
use crate::plugins::bundled::Source;
use crate::plugins::manage::{self, Change};
use crate::plugins::package::Staged;
use crate::plugins::updates::{self, UpdateState};
use crate::plugins::{State, incompatible_text, pump};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::controls::{busy_indicator, disabled_button, error_color, good_color, help_text, warn_color};
use crate::widgets::{button, checkbox, primary_button};
use filemar_core::i18n::t;
use filemar_core::settings::{PluginOff, Settings};
use filemar_core::tf;
use gpui::{
    BorrowAppContext as _, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Rgba, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};
use std::path::PathBuf;

#[derive(Default)]
pub struct PluginsPage {
    /// The folder of the plugin whose details are shown.
    pub(super) expanded: Option<PathBuf>,
    /// A plugin unpacked and waiting for the user's "Install".
    offer: Option<Box<Staged>>,
    /// The file dialog is open or the chosen file is being unpacked.
    adding: bool,
    /// Why the chosen file cannot be installed.
    error: Option<String>,
    /// The plugin (id) whose settings page is shown instead of the list.
    pub(super) settings_of: Option<String>,
    /// The fields of that page.
    pub(super) fields: super::plugin_settings::SettingFields,
}

impl PluginsPage {
    /// A worker unpacked the chosen file.
    pub fn staged(&mut self, staged: Result<Box<Staged>, String>) {
        self.adding = false;
        if let Some(old) = self.offer.take() {
            old.discard();
        }
        match staged {
            Ok(staged) => self.offer = Some(staged),
            Err(e) => self.error = Some(e),
        }
    }
}

impl Drop for PluginsPage {
    /// The settings closed with an offer nobody accepted.
    fn drop(&mut self) {
        if let Some(offer) = self.offer.take() {
            crate::dialogs::spawn_worker("plugin discard", move || offer.discard());
        }
    }
}

pub fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    window: &mut gpui::Window,
    cx: &mut Context<SettingsDialog>,
) {
    if let Some(plugin) = d.plugins.settings_of.clone().filter(|_| !r.searching()) {
        super::plugin_settings::page(d, r, &plugin, window, cx);
        return;
    }
    let p = r.p;
    r.section(t("Installed plugins"));
    if !r.searching() {
        r.add(help_text(t("Plugins add commands and menu entries to filemar. They run in a process of their own: a plugin that crashes or hangs is turned off, filemar keeps running."), p));
        r.add(toolbar(d, p, cx));
        if let Some(offer) = &d.plugins.offer {
            let card = offer_card(offer, p, cx);
            r.add(card);
        }
        if let Some(e) = &d.plugins.error {
            r.add(help_text(e.clone(), p).text_color(error_color(p)));
        }
        let plugins = &Shared::get(cx).plugins;
        if plugins.changes.busy() {
            r.add(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(busy_indicator(80.0, p))
                    .child(help_text(t("Applying the change …"), p)),
            );
        } else if let Some((text, error)) = &plugins.message {
            r.add(help_text(text.clone(), p).text_color(if *error { error_color(p) } else { p.text_secondary }));
        }
        if plugins.installed.is_empty() {
            r.add(div().pt(px(4.0)).text_color(p.text_secondary).child(t("No plugins installed yet.")));
        }
    }
    let count = Shared::get(cx).plugins.installed.len();
    for i in 0..count {
        let plugins = &Shared::get(cx).plugins;
        let plugin = &plugins.installed[i];
        let name = plugin.name();
        let description = plugin.manifest.as_ref().map(|m| m.description.clone()).unwrap_or_default();
        if !r.visible(&[&name, &description, t("Plugins")]) {
            continue;
        }
        let open = d.plugins.expanded.as_ref() == Some(&plugin.dir);
        let update = plugin.id().and_then(|id| plugins.updates.get(id)).cloned();
        let line = RowData {
            dir: plugin.dir.clone(),
            id: plugin.id().map(str::to_owned),
            name,
            version: plugin.manifest.as_ref().map(|m| m.version.clone()).unwrap_or_default(),
            state: plugin.state.clone(),
        };
        let row = row(line, update.as_ref(), open, p, cx);
        r.add(row);
        if open {
            let details = plugin_details::details(i, update.as_ref(), p, cx);
            r.add(details);
        }
    }
    r.section(t("Plugin updates"));
    r.toggle(
        t("Check for plugin updates when filemar starts"),
        t("Only plugins that name an update address are checked."),
        s.check_plugin_updates,
        |s, v| s.check_plugin_updates = v,
    );
}

/// "Add plugin …" and "Check for updates".
fn toolbar(d: &SettingsDialog, p: &Palette, cx: &mut Context<SettingsDialog>) -> Div {
    let plugins = &Shared::get(cx).plugins;
    let add = if d.plugins.adding || plugins.changes.busy() {
        disabled_button("add-plugin", format!("+  {}", t("Add plugin …")), p)
    } else {
        primary_button("add-plugin", format!("+  {}", t("Add plugin …")), p).on_click(cx.listener(|this, _, _, cx| {
            choose_file(this, cx);
        }))
    };
    let checking = plugins.updates.values().any(|s| matches!(s, UpdateState::Checking));
    let mut line = div().flex().items_center().gap(px(8.0)).pt(px(4.0)).child(add);
    if plugins.has_update_urls() {
        line = line.child(if checking {
            disabled_button("check-plugins", t("Checking …"), p)
        } else {
            button("check-plugins", t("Check for updates"), p).on_click(|_, _, cx| updates::check(None, false, cx))
        });
    }
    line
}

/// Opens the system's file dialog and unpacks the chosen file on a worker.
fn choose_file(this: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    this.plugins.adding = true;
    this.plugins.error = None;
    let options =
        PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(t("Install").into()) };
    let chosen = cx.prompt_for_paths(options);
    let (tx, folder) = (this.tx.clone(), Shared::get(cx).plugins.folder.clone());
    cx.spawn(async move |this, cx| {
        let path = match chosen.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            Ok(Err(e)) => {
                let text = tf!("The file dialog could not open: {}", e);
                let _ = this.update(cx, |d, cx| {
                    d.plugins.adding = false;
                    d.plugins.error = Some(text);
                    cx.notify();
                });
                return;
            }
            _ => None,
        };
        let Some(path) = path else {
            let _ = this.update(cx, |d, cx| {
                d.plugins.adding = false;
                cx.notify();
            });
            return;
        };
        crate::dialogs::spawn_worker("plugin stage", move || {
            let staged = crate::plugins::package::stage(&path, &folder).map(Box::new);
            let _ = tx.unbounded_send(Msg::PluginStaged(staged));
        });
    })
    .detach();
    cx.notify();
}

/// What the chosen plugin is, the warning, and "Install" / "Cancel".
fn offer_card(offer: &Staged, p: &Palette, cx: &mut Context<SettingsDialog>) -> Div {
    let m_ = &offer.manifest;
    let installed =
        Shared::get(cx).plugins.plugin(&m_.id).and_then(|p| p.manifest.as_ref().ok()).map(|m| m.version.clone());
    let action = match &installed {
        Some(v) if *v == m_.version => t("Reinstall").to_owned(),
        Some(v) => tf!("Replace version {}", v),
        None => t("Install").to_owned(),
    };
    let author = if m_.author.trim().is_empty() { t("unknown").to_owned() } else { m_.author.clone() };
    let mut card = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .my(px(8.0))
        .p(px(12.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .border_1()
        .border_color(warn_color(p))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} {}", m_.name, m_.version)))
        .child(help_text(tf!("By {}", author), p));
    if !m_.url.trim().is_empty() {
        card = card.child(help_text(m_.url.clone(), p));
    }
    if !m_.description.trim().is_empty() {
        card = card.child(div().child(m_.description.clone()));
    }
    card.child(
        div().text_color(warn_color(p)).child(t("A plugin runs with your rights: it can read, change and delete your files and start programs. Install only plugins whose author you trust.")),
    )
    .child(
        div()
            .flex()
            .gap(px(8.0))
            .pt(px(4.0))
            .child(primary_button("install-plugin", action, p).on_click(cx.listener(|this, _, _, cx| {
                let Some(staged) = this.plugins.offer.take() else { return };
                let target = Shared::get(cx).plugins.install_target(&staged.manifest.id);
                let id = staged.manifest.id.clone();
                cx.update_global::<Shared, _>(|s, _| {
                    if s.plugins.keep_off(&id, &mut s.settings) {
                        s.save_settings();
                    }
                });
                manage::request(Change::Install { staged, target }, cx);
            })))
            .child(button("cancel-plugin", t("Cancel"), p).on_click(cx.listener(|this, _, _, cx| {
                if let Some(offer) = this.plugins.offer.take() {
                    crate::dialogs::spawn_worker("plugin discard", move || offer.discard());
                }
                cx.notify();
            }))),
    )
}

/// The state of a plugin in words, with its color.
pub(super) fn state_text(state: &State, p: &Palette) -> (String, Rgba) {
    match state {
        State::Invalid(e) => (tf!("Damaged: {}", e), error_color(p)),
        State::Incompatible(why) => (incompatible_text(*why), warn_color(p)),
        State::Off(PluginOff::User) => (t("Off").to_owned(), p.text_secondary),
        State::Off(PluginOff::Crashed) => (t("Turned off: it crashed").to_owned(), error_color(p)),
        State::Off(PluginOff::Hung) => (t("Turned off: it stopped responding").to_owned(), error_color(p)),
        State::Loading => (t("Starting …").to_owned(), p.text_secondary),
        State::Running => (t("Running").to_owned(), good_color(p)),
        State::Failed(e) => (tf!("Did not start: {}", e), error_color(p)),
        State::Stopped(e) => (tf!("Plugins are off: {}", e), error_color(p)),
    }
}

/// What a list row shows of a plugin.
struct RowData {
    dir: PathBuf,
    id: Option<String>,
    name: String,
    version: String,
    state: State,
}

/// One plugin as a list row: on/off, name, version, state, update button; a click opens its details.
fn row(
    plugin: RowData,
    update: Option<&UpdateState>,
    open: bool,
    p: &Palette,
    cx: &mut Context<SettingsDialog>,
) -> impl IntoElement + use<> {
    let RowData { dir, id, name, version, state } = plugin;
    let switchable = id.is_some() && !matches!(state, State::Invalid(_) | State::Incompatible(_));
    let on = matches!(state, State::Loading | State::Running | State::Failed(_) | State::Stopped(_));
    let (state, color) = state_text(&state, p);
    let key = dir.to_string_lossy().into_owned();
    let mut switch = checkbox(("plugin-on", hash(&key)), on, "", p).when(!switchable, |d| d.opacity(0.4));
    if let Some(id) = id.clone().filter(|_| switchable) {
        switch = switch.on_click(move |_, _, cx| {
            cx.stop_propagation();
            if on { pump::turn_off(&id, cx) } else { pump::turn_on(&id, cx) }
        });
    }
    let mut line = div()
        .id(("plugin", hash(&key)))
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(m::CONTROL_HEIGHT + 8.0))
        .px(px(8.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .when(open, |d| d.bg(mix(p.content, p.text, 0.06)))
        .hover(|s| s.bg(mix(p.content, p.text, 0.06)))
        .child(div().text_color(p.text_secondary).child(if open { "▾" } else { "▸" }))
        .child(switch)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
        .child(div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(version))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(m::FONT_SMALL))
                .text_color(color)
                .child(state),
        );
    line = match (update, id) {
        (Some(UpdateState::Available(release)), Some(id)) => {
            line.child(primary_button(("plugin-update", hash(&key)), tf!("Update to {}", release.version), p).on_click(
                move |_, _, cx| {
                    cx.stop_propagation();
                    updates::install(&id, cx);
                },
            ))
        }
        (Some(UpdateState::Fetching), _) => line.child(help_text(t("Downloading …"), p)),
        (Some(UpdateState::Checking), _) => line.child(help_text(t("Checking …"), p)),
        _ => line,
    };
    line.on_click(cx.listener(move |this, _, _, cx| {
        this.plugins.expanded = if open { None } else { Some(dir.clone()) };
        cx.notify();
    }))
}

/// A stable number for element ids from a plugin's folder.
pub(super) fn hash(text: &str) -> usize {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish() as usize
}

/// Removes plugin `i` of the installed list (moved to the trash once the host stopped). Removing an update of a
/// plugin that comes with filemar brings that one back, as it was turned on or off.
pub(super) fn remove(i: usize, cx: &mut gpui::App) {
    let Some((dir, name, id, source)) = Shared::get(cx)
        .plugins
        .installed
        .get(i)
        .map(|p| (p.dir.clone(), p.name(), p.id().map(str::to_owned), p.source))
    else {
        return;
    };
    if source == Source::Bundled {
        return;
    }
    if let Some(id) = id.filter(|_| !source.ships()) {
        update_settings(cx, |s| _ = s.plugins_off.remove(&id));
    }
    manage::request(Change::Remove { dir, name }, cx);
}
