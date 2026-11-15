//! Import and export of a managed list: a plain text file with one path per line (core `places`). The file is
//! chosen in the system's file dialog; reading and writing run on a worker, the result comes back as a
//! [`super::super::Msg::Places`]. Imported favorites that are files go to the favorite files, everything else is
//! a folder.

use super::super::{Msg, SettingsDialog};
use filemar_core::i18n::t;
use filemar_core::places::{PlaceList, format_path_list, parse_path_list};
use filemar_core::tf;
use gpui::{Context, PathPromptOptions};
use std::path::PathBuf;

/// The result of an import or export.
pub enum Done {
    /// The list's file was written: where and how many entries.
    Exported(PlaceList, PathBuf, usize),
    /// The paths a file lists: folders and (favorites only) files.
    Imported(PlaceList, Vec<String>, Vec<String>),
    Failed(PlaceList, String),
    /// The file dialog was closed without a choice.
    Canceled,
}

/// The file name the export suggests.
fn suggested_name(list: PlaceList) -> &'static str {
    match list {
        PlaceList::Pinned => "filemar-pinned.txt",
        PlaceList::Favorites => "filemar-favorites.txt",
        PlaceList::Bookmarks => "filemar-bookmarks.txt",
    }
}

fn dialog_failed(list: PlaceList, e: impl std::fmt::Display) -> Done {
    Done::Failed(list, tf!("The file dialog could not open: {}", e))
}

/// Asks where to save `paths` and writes them there.
pub fn export(d: &mut SettingsDialog, list: PlaceList, paths: Vec<String>, cx: &mut Context<SettingsDialog>) {
    d.places.start(list);
    let home = std::env::home_dir().unwrap_or_default();
    let chosen = cx.prompt_for_new_path(&home, Some(suggested_name(list)));
    let tx = d.tx.clone();
    cx.spawn(async move |_, _| {
        let path = match chosen.await {
            Ok(Ok(Some(path))) => path,
            Ok(Err(e)) => {
                let _ = tx.unbounded_send(Msg::Places(dialog_failed(list, e)));
                return;
            }
            _ => {
                let _ = tx.unbounded_send(Msg::Places(Done::Canceled));
                return;
            }
        };
        crate::dialogs::spawn_worker("places-export", move || {
            let text = format_path_list(paths.iter().map(String::as_str));
            let done = match std::fs::write(&path, text) {
                Ok(()) => Done::Exported(list, path, paths.len()),
                Err(e) => Done::Failed(list, e.to_string()),
            };
            let _ = tx.unbounded_send(Msg::Places(done));
        });
    })
    .detach();
    cx.notify();
}

/// Asks for a file and reads the paths it lists.
pub fn import(d: &mut SettingsDialog, list: PlaceList, cx: &mut Context<SettingsDialog>) {
    d.places.start(list);
    let options =
        PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(t("Import").into()) };
    let chosen = cx.prompt_for_paths(options);
    let tx = d.tx.clone();
    cx.spawn(async move |_, _| {
        let path = match chosen.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            Ok(Err(e)) => {
                let _ = tx.unbounded_send(Msg::Places(dialog_failed(list, e)));
                return;
            }
            _ => None,
        };
        let Some(path) = path else {
            let _ = tx.unbounded_send(Msg::Places(Done::Canceled));
            return;
        };
        crate::dialogs::spawn_worker("places-import", move || {
            let done = match std::fs::read_to_string(&path) {
                Ok(text) => {
                    let paths = parse_path_list(&text);
                    // Only favorites hold files; a path that is not there (yet) counts as a folder.
                    let (files, folders) = if list == PlaceList::Favorites {
                        paths.into_iter().partition(|p| std::path::Path::new(p).is_file())
                    } else {
                        (Vec::new(), paths)
                    };
                    Done::Imported(list, folders, files)
                }
                Err(e) => Done::Failed(list, e.to_string()),
            };
            let _ = tx.unbounded_send(Msg::Places(done));
        });
    })
    .detach();
    cx.notify();
}
