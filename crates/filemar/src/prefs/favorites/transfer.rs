//! Import and export of the favorites: a plain text file with one path per line (core `places`). The file is chosen
//! in the system's file dialog; reading and writing run on a worker, the result comes back as a
//! [`Msg::Favorites`]. An imported path that is a file becomes a favorite file, everything else (also
//! a path that is not there yet) a folder.

use super::super::dialog::SettingsDialog;
use super::super::msg::{FavoritesDone as Done, Msg, TransferFailure};
use filemar_core::navigation::{Favorite, format_path_list, parse_path_list};
use filemar_fs::listing::{ItemKind, stat_std};
use filemar_i18n::t;
use gpui::{Context, PathPromptOptions};
use std::path::Path;

fn dialog_failed(e: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Done {
    Done::Failed(TransferFailure::FileDialog(e.into()))
}

/// Asks where to save `paths` and writes them there.
pub(crate) fn export(d: &mut SettingsDialog, paths: Vec<String>, cx: &mut Context<SettingsDialog>) {
    d.parts_mut().favorites.start();
    let home = std::env::home_dir().unwrap_or_default();
    let chosen = cx.prompt_for_new_path(&home, Some("filemar-favorites.txt"));
    let tx = d.sender();
    cx.spawn(async move |_, _| {
        let path = match chosen.await {
            Ok(Ok(Some(path))) => path,
            Ok(Err(e)) => {
                let _ = tx.unbounded_send(Msg::Favorites(dialog_failed(e)));
                return;
            }
            _ => {
                let _ = tx.unbounded_send(Msg::Favorites(Done::Canceled));
                return;
            }
        };
        filemar_ui_base::worker::spawn("favorites-export", move || {
            let text = format_path_list(paths.iter().map(String::as_str));
            let done = match std::fs::write(&path, text) {
                Ok(()) => Done::Exported { to: path, entries: paths.len() },
                Err(e) => Done::Failed(TransferFailure::File(e)),
            };
            let _ = tx.unbounded_send(Msg::Favorites(done));
        });
    })
    .detach();
    cx.notify();
}

/// Asks for a file and reads the paths it lists.
pub(crate) fn import(d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    d.parts_mut().favorites.start();
    let options =
        PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(t("prefs.import").into()) };
    let chosen = cx.prompt_for_paths(options);
    let tx = d.sender();
    cx.spawn(async move |_, _| {
        let path = match chosen.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            Ok(Err(e)) => {
                let _ = tx.unbounded_send(Msg::Favorites(dialog_failed(e)));
                return;
            }
            _ => None,
        };
        let Some(path) = path else {
            let _ = tx.unbounded_send(Msg::Favorites(Done::Canceled));
            return;
        };
        filemar_ui_base::worker::spawn("favorites-import", move || {
            let done = match std::fs::read_to_string(&path) {
                Ok(text) => Done::Imported(
                    parse_path_list(&text)
                        .iter()
                        .filter_map(|p| {
                            let kind = stat_std(Path::new(p)).map_or(ItemKind::Folder, |m| m.kind);
                            crate::archive::favorite_target(Path::new(p), kind).map(Favorite::new)
                        })
                        .collect(),
                ),
                Err(e) => Done::Failed(TransferFailure::File(e)),
            };
            let _ = tx.unbounded_send(Msg::Favorites(done));
        });
    })
    .detach();
    cx.notify();
}

/// Reads the folders pinned in the system's file manager (Explorer's Quick access, the GTK bookmarks, the
/// favorites in the Finder's sidebar) and adds them.
pub(crate) fn import_system(d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    d.parts_mut().favorites.start();
    let (platform, tx) = (filemar_platform::current(), d.sender());
    filemar_ui_base::worker::spawn("favorites-system", move || {
        let done = match platform.places().system_pinned_folders() {
            Ok(found) => Done::Imported(
                found
                    .iter()
                    .filter_map(|p| crate::archive::favorite_target(p, ItemKind::Folder))
                    .map(Favorite::new)
                    .collect(),
            ),
            Err(e) => Done::Failed(TransferFailure::System(e)),
        };
        let _ = tx.unbounded_send(Msg::Favorites(done));
    });
    cx.notify();
}
