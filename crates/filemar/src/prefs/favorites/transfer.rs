//! Import and export of the favorites: a plain text file with one path per line (core `places`). The file is chosen
//! in the system's file dialog; reading and writing run on a worker, the result comes back as a
//! [`super::super::Msg::Favorites`]. An imported path that is a file becomes a favorite file, everything else (also
//! a path that is not there yet) a folder.

use super::super::{Msg, SettingsDialog};
use filemar_core::navigation::{Favorite, format_path_list, parse_path_list};
use filemar_i18n::t;
use filemar_i18n::tf;
use gpui::{Context, PathPromptOptions};
use std::path::PathBuf;

/// The result of an import or export.
pub(crate) enum Done {
    /// The file was written: where and how many entries.
    Exported(PathBuf, usize),
    /// The favorites a file (or the system) lists.
    Imported(Vec<Favorite>),
    Failed(String),
    /// The file dialog was closed without a choice.
    Canceled,
}

fn dialog_failed(e: impl std::fmt::Display) -> Done {
    Done::Failed(tf!("prefs.file_dialog_could_not", e))
}

/// Asks where to save `paths` and writes them there.
pub(crate) fn export(d: &mut SettingsDialog, paths: Vec<String>, cx: &mut Context<SettingsDialog>) {
    d.favorites.start();
    let home = std::env::home_dir().unwrap_or_default();
    let chosen = cx.prompt_for_new_path(&home, Some("filemar-favorites.txt"));
    let tx = d.tx.clone();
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
        crate::worker::spawn("favorites-export", move || {
            let text = format_path_list(paths.iter().map(String::as_str));
            let done = match std::fs::write(&path, text) {
                Ok(()) => Done::Exported(path, paths.len()),
                Err(e) => Done::Failed(e.to_string()),
            };
            let _ = tx.unbounded_send(Msg::Favorites(done));
        });
    })
    .detach();
    cx.notify();
}

/// Asks for a file and reads the paths it lists.
pub(crate) fn import(d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    d.favorites.start();
    let options =
        PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(t("prefs.import").into()) };
    let chosen = cx.prompt_for_paths(options);
    let tx = d.tx.clone();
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
        crate::worker::spawn("favorites-import", move || {
            let done = match std::fs::read_to_string(&path) {
                Ok(text) => Done::Imported(
                    parse_path_list(&text)
                        .iter()
                        .map(|p| Favorite::new(p, std::path::Path::new(p).is_file()))
                        .collect(),
                ),
                Err(e) => Done::Failed(e.to_string()),
            };
            let _ = tx.unbounded_send(Msg::Favorites(done));
        });
    })
    .detach();
    cx.notify();
}

/// Reads the folders pinned in the system's file manager (Explorer's Quick access, the GTK bookmarks) and adds them.
pub(crate) fn import_system(d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    d.favorites.start();
    let (platform, tx) = (filemar_platform::current(), d.tx.clone());
    crate::worker::spawn("favorites-system", move || {
        let found = platform.places().system_pinned_folders();
        let favorites = found.iter().map(|p| Favorite::new(&p.to_string_lossy(), false)).collect();
        let _ = tx.unbounded_send(Msg::Favorites(Done::Imported(favorites)));
    });
    cx.notify();
}
