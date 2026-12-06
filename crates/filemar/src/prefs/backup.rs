//! The "Settings" page of the settings window: export the settings to a file and replace them with an exported file, and
//! open the settings folder. The file is chosen in the system's file dialog (which itself asks before overwriting an
//! existing file); reading and writing run on a worker and the result shows below the buttons. The current settings
//! are replaced only after a question, and a copy of them is kept next to `settings.toml`.

use super::dialog::SettingsDialog;
use super::parts::backup::BEFORE_IMPORT;
use super::rows::Rows;
use crate::action_error::Action;
use crate::app_state::discovery::Discovery;
use crate::widgets::controls::{disabled_button, help_text};
use crate::widgets::{button, primary_button};
use filemar_core::settings::Settings;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::notice::Severity;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::metrics as m;
use gpui::{Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};

/// Export and import of the settings, the question before replacing them and the last result.
pub(crate) fn rows(d: &mut SettingsDialog, r: &mut Rows, settings: &Settings, cx: &mut Context<SettingsDialog>) {
    let tx = d.sender();
    let backup = &d.parts().backup;
    r.section(t("prefs.back_up_settings"));
    let help = t("prefs.exports_theme_shortcuts_favorites");
    let (export_label, import_label) = (t("prefs.export_dialog"), t("prefs.import_dialog"));
    if !r.visible(&[t("prefs.back_up_settings"), export_label, import_label, help]) {
        return;
    }
    let p = r.p();
    r.add(help_text(help, p));
    let line = div().flex().items_center().gap(px(m::SETTINGS_SPACE_M));
    let line = if backup.busy() {
        line.child(disabled_button("export", export_label, p)).child(disabled_button("import", import_label, p))
    } else {
        let (settings, export_tx, import_tx) = (settings.clone(), tx.clone(), tx.clone());
        line.child(button("export", export_label, p).on_click(cx.listener(move |this, _, _, cx| {
            this.parts_mut().backup.export(settings.clone(), export_tx.clone(), cx);
            cx.notify();
        })))
        .child(button("import", import_label, p).on_click(cx.listener(move |this, _, _, cx| {
            this.parts_mut().backup.import(import_tx.clone(), cx);
            cx.notify();
        })))
    };
    r.add(line);
    if let Some((path, left_out)) = backup.question() {
        let copy = Discovery::get(cx).config_dir().join(BEFORE_IMPORT);
        let mut text = tf!("prefs.replace_all_current_settings", path.display(), copy.display());
        if !left_out.is_empty() {
            text.push(' ');
            text.push_str(&tf!("prefs.version_cannot_read", left_out));
        }
        let current = settings.clone();
        r.add(help_text(text, p).text_color(p.text));
        r.add(
            div()
                .flex()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(primary_button("backup-yes", t("prefs.replace_settings"), p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.parts_mut().backup.replace(current.clone(), tx.clone(), cx);
                        cx.notify();
                    },
                )))
                .child(button("backup-no", t("common.cancel"), p).on_click(cx.listener(|this, _, _, cx| {
                    this.parts_mut().backup.cancel_question();
                    cx.notify();
                }))),
        );
    }
    if let Some(shown) = backup.message() {
        let color = match shown.severity {
            Severity::Error => Tone::Error.color(p),
            Severity::Info => p.text_secondary,
        };
        r.add(help_text(shown.text.to_string(), p).text_color(color));
    }
}

/// Where the settings live, with a button that opens the folder.
pub(crate) fn folder_rows(r: &mut Rows, cx: &mut Context<SettingsDialog>) {
    let p = r.p();
    let (platform, config_dir) = (filemar_platform::current(), Discovery::get(cx).config_dir().to_path_buf());
    r.section(t("prefs.settings_folder"));
    let folder = config_dir.to_string_lossy().into_owned();
    let label = t("prefs.open_settings_folder");
    if r.visible(&[label, &folder]) {
        let open = button("open-config", label, p).on_click(move |_, _, _| {
            // filemar's own settings folder.
            let dir = filemar_fs::path::LocalPath::from_system(config_dir.clone());
            // Opening may start another program: keep it off the UI thread.
            filemar_ui_base::worker::spawn("open-config", move || {
                if let Err(e) = platform.launcher().open(&dir, None) {
                    filemar_ui_base::notice::failure(Action::Open(dir.into_path_buf()).failed(e));
                }
            });
        });
        r.setting(&folder, "", open);
    }
}
