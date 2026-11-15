//! The details of one plugin on the plugins page: description, author, web site, folders, its commands with their
//! shortcuts, the update state with "Check for updates", "Remove" (to the trash; not for a plugin that comes with
//! filemar), and its log, newest line first.

use super::SettingsDialog;
use super::plugins::{hash, remove};
use crate::commands::keymap;
use crate::plugins::bundled::Source;
use crate::plugins::updates::{self, UpdateState};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::button;
use crate::widgets::controls::{error_color, help_text, label_column, link};
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_platform::ParentWindow;
use filemar_plugin_host::client::LogLevel;
use gpui::{
    Context, Div, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};

/// Log lines shown before the box scrolls.
const LOG_HEIGHT_LINES: f32 = 10.0;

/// The details of installed plugin `i`.
pub fn details(i: usize, update: Option<&UpdateState>, p: &'static Palette, cx: &mut Context<SettingsDialog>) -> Div {
    let shared = Shared::get(cx);
    let plugins = &shared.plugins;
    let plugin = &plugins.installed[i];
    let key = hash(&plugin.dir.to_string_lossy());
    let mut out = div().flex().flex_col().gap(px(6.0)).pl(px(28.0)).pr(px(8.0)).pt(px(4.0)).pb(px(10.0));
    let field =
        |label: &str, value: Div| div().flex().items_start().child(label_column(label.to_owned(), 140.0)).child(value);
    if let Ok(manifest) = &plugin.manifest {
        if !manifest.description.trim().is_empty() {
            out = out.child(div().child(manifest.description.clone()));
        }
        if !manifest.author.trim().is_empty() {
            out = out.child(field(t("Author"), div().child(manifest.author.clone())));
        }
        let url = manifest.url.trim().to_owned();
        if !url.is_empty() {
            let platform = shared.platform;
            let site = link(("plugin-url", key), url.clone(), p).on_click(move |_, _, _| {
                let url = url.clone();
                crate::dialogs::spawn_worker("open-url", move || {
                    if let Err(e) = platform.open(std::path::Path::new(&url), ParentWindow(0)) {
                        crate::notice::error(filemar_core::tf!("Cannot open “{}”: {}", url, e));
                    }
                });
            });
            out = out.child(field(t("Web site"), div().child(site)));
        }
        out = out.child(field(t("Data folder"), help_text(plugins.data_dir(&manifest.id).display().to_string(), p)));
        if manifest.process == filemar_plugin_host::manifest::Process::Own {
            let own = t("Runs in a process of its own: its crash or hang stops no other plugin.");
            out = out.child(field(t("Process"), help_text(own, p)));
        }
    }
    out = out.child(field(t("Folder"), help_text(plugin.dir.display().to_string(), p)));
    if plugin.source.ships() {
        let origin = match plugin.source {
            Source::Update => t("Comes with filemar; this is a newer version from its updates."),
            _ => t("Comes with filemar."),
        };
        out = out.child(field(t("Source"), help_text(origin, p)));
    }
    if let Some(id) = plugin.id() {
        let commands: Vec<_> = plugins.contributions.commands().iter().filter(|c| c.plugin == id).collect();
        if !commands.is_empty() {
            let mut list = div().flex().flex_col();
            for c in commands {
                let keys = plugins.contributions.shortcut(c, &shared.settings.shortcuts).map(keymap::label);
                let text = match keys {
                    Some(keys) => format!("{}  ({keys})", c.title),
                    None => c.title.clone(),
                };
                list = list.child(div().child(text));
            }
            out = out.child(field(t("Commands"), list));
        }
    }
    let update_text = match update {
        Some(UpdateState::UpToDate) => Some((t("This is the newest version.").to_owned(), false)),
        Some(UpdateState::Available(r)) if !r.notes.trim().is_empty() => {
            Some((tf!("Version {}: {}", r.version, r.notes.trim()), false))
        }
        Some(UpdateState::Failed(e)) => Some((tf!("The update did not work: {}", e), true)),
        _ => None,
    };
    if let Some((text, error)) = update_text {
        out = out.child(help_text(text, p).text_color(if error { error_color(p) } else { p.text_secondary }));
    }
    let mut buttons = div().flex().gap(px(8.0)).pt(px(4.0));
    let busy = plugins.changes.busy();
    let can_check = plugin.manifest.as_ref().is_ok_and(|m| m.update_url.is_some());
    if let (true, Some(id)) = (can_check, plugin.id()) {
        let id = id.to_owned();
        buttons = buttons.child(if matches!(update, Some(UpdateState::Checking | UpdateState::Fetching)) || busy {
            crate::widgets::controls::disabled_button(("plugin-check", key), t("Check for updates"), p)
        } else {
            button(("plugin-check", key), t("Check for updates"), p)
                .on_click(move |_, _, cx| updates::check(Some(&id), false, cx))
        });
    }
    if let Some(id) = plugin.id().filter(|id| plugins.settings.has(id)) {
        let id = id.to_owned();
        buttons = buttons.child(button(("plugin-settings", key), t("Settings …"), p).on_click(cx.listener(
            move |this, _, _, cx| {
                this.plugins.settings_of = Some(id.clone());
                cx.notify();
            },
        )));
    }
    // A plugin that comes with filemar belongs to the program; only its update can be removed.
    if plugin.source != Source::Bundled {
        let label = if plugin.source == Source::Update { t("Remove update") } else { t("Remove") };
        buttons = buttons.child(if busy {
            crate::widgets::controls::disabled_button(("plugin-remove", key), label, p)
        } else {
            button(("plugin-remove", key), label, p).on_click(cx.listener(move |this, _, _, cx| {
                this.plugins.expanded = None;
                remove(i, cx);
            }))
        });
    }
    out = out.child(buttons);
    out.child(log(i, key, p, cx))
}

/// The plugin's log, newest line first, in a box that scrolls.
fn log(i: usize, key: usize, p: &Palette, cx: &mut Context<SettingsDialog>) -> Div {
    let plugins = &Shared::get(cx).plugins;
    let Some(id) = plugins.installed[i].id() else { return div() };
    let mut lines = div().flex().flex_col();
    let mut empty = true;
    for line in plugins.log(id).iter().rev() {
        empty = false;
        let color = match line.level {
            LogLevel::Error => error_color(p),
            LogLevel::Warn => crate::widgets::controls::warn_color(p),
            LogLevel::Info => p.text,
            LogLevel::Debug => p.text_secondary,
        };
        lines = lines.child(div().text_color(color).child(line.text.clone()));
    }
    if empty {
        lines = lines.child(div().text_color(p.text_secondary).child(t("Nothing logged yet.")));
    }
    let height = LOG_HEIGHT_LINES * (m::FONT_SMALL + 6.0);
    div().flex().flex_col().gap(px(2.0)).pt(px(6.0)).child(help_text(t("Log"), p)).child(
        div()
            .id(("plugin-log", key))
            .max_h(px(height))
            .overflow_y_scroll()
            .p(px(6.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .bg(mix(p.content, p.text, 0.04))
            .text_size(px(m::FONT_SMALL))
            .child(lines),
    )
}
