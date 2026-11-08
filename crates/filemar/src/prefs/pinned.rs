//! "Pinned folders" on the files page: the navigation pane's pinned folders (reorder, remove) and the import of the
//! folders pinned in the system's file manager (Explorer's Quick access, GTK bookmarks), read on a worker.

use super::rows::{Rows, update_settings};
use super::{Msg, SettingsDialog};
use crate::shared::Shared;
use crate::widgets::controls::{help_text, small_button};
use crate::widgets::{Tooltip, button};
use filemar_core::history::FolderList as _;
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use filemar_core::tf;
use futures::channel::mpsc::UnboundedSender;
use gpui::{BorrowAppContext as _, Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};
use std::path::PathBuf;

#[derive(Default)]
pub struct PinnedPage {
    running: bool,
    message: Option<String>,
}

impl PinnedPage {
    pub fn rows(&mut self, r: &mut Rows, s: &Settings, tx: UnboundedSender<Msg>, cx: &mut Context<SettingsDialog>) {
        let platform = Shared::get(cx).platform;
        let explorer = platform.capabilities().shell_links;
        let import = if explorer { t("Import pinned folders from Explorer") } else { t("Import bookmarks") };
        r.section(t("Pinned folders"));
        let help = t("Shown at the top of the navigation pane.");
        if !r.visible(&[t("Pinned folders"), import, help]) {
            return;
        }
        let p = r.p;
        r.add(help_text(help, p));
        let case = platform.path_case();
        let count = s.pinned_folders.len();
        for (i, path) in s.pinned_folders.iter().enumerate() {
            let removed = path.clone();
            let up = small_button(("pin-up", i), "↑", i > 0, p).tooltip(Tooltip::text(t("Move up")));
            let down = small_button(("pin-down", i), "↓", i + 1 < count, p).tooltip(Tooltip::text(t("Move down")));
            let up = if i > 0 {
                up.on_click(move |_, _, cx| update_settings(cx, |s| _ = s.pinned_folders.move_folder(i, -1)))
            } else {
                up
            };
            let down = if i + 1 < count {
                down.on_click(move |_, _, cx| update_settings(cx, |s| _ = s.pinned_folders.move_folder(i, 1)))
            } else {
                down
            };
            let remove = small_button(("pin-remove", i), "✕", true, p)
                .tooltip(Tooltip::text(t("Unpin from navigation pane")))
                .on_click(move |_, _, cx| update_settings(cx, |s| _ = s.pinned_folders.remove_folder(&removed, case)));
            r.add(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(up)
                    .child(down)
                    .child(remove)
                    .child(div().pl(px(6.0)).child(path.clone())),
            );
        }
        let button = button("import-pins", import, p);
        let button = if self.running {
            crate::widgets::controls::disabled_button("import-pins", import, p)
        } else {
            button.on_click(cx.listener(move |this, _, _, cx| {
                this.pinned.running = true;
                let tx = tx.clone();
                crate::dialogs::spawn_worker("import-pins", move || {
                    let _ = tx.unbounded_send(Msg::Pinned(platform.system_pinned_folders()));
                });
                cx.notify();
            }))
        };
        r.add(div().flex().child(button));
        if let Some(text) = &self.message {
            r.add(help_text(text.clone(), p));
        }
    }

    /// The system's pinned folders arrived: pin the new ones.
    pub fn found(&mut self, found: Vec<PathBuf>, cx: &mut Context<SettingsDialog>) {
        self.running = false;
        let added = cx.update_global::<Shared, _>(|shared, _| {
            let case = shared.platform.path_case();
            let added =
                found.iter().filter(|p| shared.settings.pinned_folders.add_folder(&p.to_string_lossy(), case)).count();
            if added > 0 {
                shared.save_settings();
            }
            added
        });
        self.message = Some(match (found.len(), added) {
            (0, _) => t("No pinned folders found.").to_owned(),
            (_, 0) => t("All of them are pinned already.").to_owned(),
            (_, n) => tf!("{} folders pinned.", n),
        });
    }
}
