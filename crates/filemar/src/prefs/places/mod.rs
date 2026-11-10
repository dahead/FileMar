//! Settings → Pinned, Favorites and Bookmarks: the lists of the navigation pane's sections of the same names
//! ("Manage …" in a section header's menu opens them). Every entry can be shown or hidden in the pane (it stays
//! in the list), removed (with Undo) and – where the order is filemar's or the bookmarks file's – moved with the
//! arrows or by dragging; each list is exported to and imported from a text file with one path per line.
//! Pinned is Explorer's Quick access on Windows (removing unpins, Explorer keeps the order), Bookmarks are the GTK
//! bookmarks on Linux (edited in place).

mod entries;
pub mod ops;
pub mod transfer;

use super::rows::Rows;
use super::{Msg, SettingsDialog};
use crate::shared::Shared;
use crate::widgets::button;
use crate::widgets::controls::{disabled_button, error_color, help_text, link};
use entries::{Entry, ListSpec};
use filemar_core::i18n::t;
use filemar_core::paths::PathCase;
use filemar_core::places::PlaceList;
use filemar_core::settings::Settings;
use filemar_core::tf;
use gpui::{Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};
use ops::Kind;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use transfer::Done;

#[derive(Default)]
pub struct PlacesPage {
    /// An import or export of this list is running.
    busy: Option<PlaceList>,
    /// The last result: list, text, whether it is an error.
    message: Option<(PlaceList, String, bool)>,
    /// The last removed entry ("Undo").
    removed: Option<ops::Removed>,
}

impl PlacesPage {
    fn start(&mut self, list: PlaceList) {
        self.busy = Some(list);
        self.message = None;
    }

    /// An import or export finished.
    pub fn done(&mut self, done: Done, cx: &mut Context<SettingsDialog>) {
        self.busy = None;
        self.message = match done {
            Done::Exported(list, path, n) => Some((list, tf!("{} entries saved to {}", n, path.display()), false)),
            Done::Imported(list, folders, files) => {
                let total = folders.len() + files.len();
                let added = match list {
                    PlaceList::Pinned => ops::add(Kind::Pinned, &folders, cx),
                    PlaceList::Favorites => {
                        ops::add(Kind::FavoriteFolders, &folders, cx) + ops::add(Kind::FavoriteFiles, &files, cx)
                    }
                    PlaceList::Bookmarks => ops::add(Kind::Bookmarks, &folders, cx),
                };
                let text = match (total, added) {
                    (0, _) => t("The file lists no paths.").to_owned(),
                    (_, 0) => t("All of them are in the list already.").to_owned(),
                    (total, added) if added == total => tf!("{} entries added.", added),
                    (total, added) => tf!("{} entries added, {} were in the list already.", added, total - added),
                };
                Some((list, text, false))
            }
            Done::Failed(list, e) => Some((list, tf!("That did not work: {}", e), true)),
            Done::Canceled => None,
        };
    }

    /// The system's pinned folders (Linux: the GTK bookmarks) arrived for "Import bookmarks": pin the new ones.
    pub fn found(&mut self, found: Vec<PathBuf>, cx: &mut Context<SettingsDialog>) {
        self.busy = None;
        let paths: Vec<String> = found.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let added = ops::add(Kind::Pinned, &paths, cx);
        let text = match (found.len(), added) {
            (0, _) => t("No pinned folders found.").to_owned(),
            (_, 0) => t("All of them are pinned already.").to_owned(),
            (_, n) => tf!("{} folders pinned.", n),
        };
        self.message = Some((PlaceList::Pinned, text, false));
    }
}

fn folder_name(path: &str) -> String {
    crate::tabs::folder_title(Path::new(path)).into_owned()
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// The shown entries of `paths` with their names and whether the pane leaves them out.
fn entries_of(
    paths: &[String],
    list: PlaceList,
    names: fn(&str) -> String,
    s: &Settings,
    case: PathCase,
) -> Vec<Entry> {
    paths
        .iter()
        .map(|path| Entry {
            path: path.clone(),
            name: names(path).into(),
            hidden: s.hidden_places.is_hidden(list, path, case),
        })
        .collect()
}

/// A list's rows, or a line saying it is empty.
fn list_rows(
    r: &mut Rows,
    kind: Kind,
    id: &'static str,
    paths: Vec<String>,
    spec: (bool, &'static str, &'static str),
    s: &Settings,
    cx: &mut Context<SettingsDialog>,
) {
    let (reorder, remove_tip, empty) = spec;
    let case = Shared::get(cx).platform.path_case();
    let names = if kind == Kind::FavoriteFiles { file_name } else { folder_name };
    let shown = entries_of(&paths, kind.list(), names, s, case);
    if shown.is_empty() {
        if r.visible(&[empty]) {
            let p = r.p;
            r.add(help_text(empty, p));
        }
        return;
    }
    let apply = ops::apply(kind, Rc::from(paths));
    entries::rows(r, ListSpec { id, entries: &shown, reorder, remove_tip }, apply, cx);
}

/// "Removed …  Undo", the last result and the error of the system's list, below the entries of `list`.
fn status_rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    list: PlaceList,
    error: Option<String>,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p;
    if let Some(removed) = d.places.removed.as_ref().filter(|x| x.kind.list() == list) {
        let name =
            Path::new(&removed.path).file_name().map_or(removed.path.clone(), |n| n.to_string_lossy().into_owned());
        let undo = link("places-undo", t("Undo"), p).on_click(cx.listener(|this, _, _, cx| {
            if let Some(removed) = this.places.removed.take() {
                ops::restore(&removed, cx);
            }
            cx.notify();
        }));
        r.add(div().flex().items_center().gap(px(8.0)).child(help_text(tf!("Removed “{}”.", name), p)).child(undo));
    }
    let message = d.places.message.as_ref().filter(|(l, ..)| *l == list).map(|(_, text, e)| (text.clone(), *e));
    for (text, is_error) in message.into_iter().chain(error.map(|e| (e, true))) {
        r.add(help_text(text, p).text_color(if is_error { error_color(p) } else { p.text_secondary }));
    }
}

/// The section with "Import …" and "Export …" (`paths`: what an export writes) and, for Pinned on Linux,
/// "Import bookmarks".
fn transfer_rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    list: PlaceList,
    paths: Vec<String>,
    cx: &mut Context<SettingsDialog>,
) {
    r.section(t("Import and export"));
    let help = t("A plain text file with one path per line. Importing adds what is missing and skips duplicates.");
    let gtk = list == PlaceList::Pinned && !Shared::get(cx).pins.active() && Shared::get(cx).bookmarks.active();
    if !r.visible(&[t("Import and export"), t("Import …"), t("Export …"), help]) {
        return;
    }
    let p = r.p;
    r.add(help_text(help, p));
    let mut line = div().flex().items_center().gap(px(8.0));
    if d.places.busy.is_some() {
        line = line.child(disabled_button("places-import", t("Import …"), p)).child(disabled_button(
            "places-export",
            t("Export …"),
            p,
        ));
        if gtk {
            line = line.child(disabled_button("places-gtk", t("Import bookmarks"), p));
        }
    } else {
        line = line
            .child(
                button("places-import", t("Import …"), p)
                    .on_click(cx.listener(move |this, _, _, cx| transfer::import(this, list, cx))),
            )
            .child(
                button("places-export", t("Export …"), p)
                    .on_click(cx.listener(move |this, _, _, cx| transfer::export(this, list, paths.clone(), cx))),
            );
        if gtk {
            let platform = Shared::get(cx).platform;
            line = line.child(button("places-gtk", t("Import bookmarks"), p).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.places.start(PlaceList::Pinned);
                    let tx = this.tx.clone();
                    crate::dialogs::spawn_worker("import-pins", move || {
                        let _ = tx.unbounded_send(Msg::Pinned(platform.system_pinned_folders()));
                    });
                    cx.notify();
                },
            )));
        }
    }
    r.add(line);
}

/// Settings → Pinned.
pub fn pinned(d: &mut SettingsDialog, r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let pins = Shared::get(cx).pins.snapshot();
    let system = Shared::get(cx).pins.active();
    let (paths, help, error) = if system {
        let paths = pins.folders.iter().flatten().map(|p| p.to_string_lossy().into_owned()).collect();
        let help =
            t("Explorer's Quick access: removing a folder unpins it in Explorer as well. Explorer keeps the order.");
        (paths, help, pins.error.clone())
    } else {
        (
            s.pinned_folders.clone(),
            t("Shown at the top of the navigation pane. Drag an entry or use the arrows to change the order."),
            None,
        )
    };
    r.section(t("Pinned folders"));
    if r.visible(&[t("Pinned folders"), help]) {
        let p = r.p;
        r.add(help_text(help, p));
    }
    let tip = if system { t("Unpin from Quick access") } else { t("Unpin from navigation pane") };
    list_rows(r, Kind::Pinned, "pinned", paths.clone(), (!system, tip, t("No pinned folders.")), s, cx);
    status_rows(d, r, PlaceList::Pinned, error, cx);
    transfer_rows(d, r, PlaceList::Pinned, paths, cx);
}

/// Settings → Favorites: folders, then files.
pub fn favorites(d: &mut SettingsDialog, r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let tip = t("Remove from favorites");
    r.section(t("Favorite folders"));
    let help = t(
        "Add folders and files with “Add to favorites” in their context menu. Drag an entry or use the arrows to change the order.",
    );
    if r.visible(&[t("Favorite folders"), help]) {
        let p = r.p;
        r.add(help_text(help, p));
    }
    list_rows(
        r,
        Kind::FavoriteFolders,
        "fav-folders",
        s.favorites.clone(),
        (true, tip, t("No favorite folders.")),
        s,
        cx,
    );
    r.section(t("Favorite files"));
    list_rows(
        r,
        Kind::FavoriteFiles,
        "fav-files",
        s.favorite_files.clone(),
        (true, tip, t("No favorite files.")),
        s,
        cx,
    );
    status_rows(d, r, PlaceList::Favorites, None, cx);
    let all = s.favorites.iter().chain(&s.favorite_files).cloned().collect();
    transfer_rows(d, r, PlaceList::Favorites, all, cx);
}

/// Settings → Bookmarks (where the platform has them).
pub fn bookmarks(d: &mut SettingsDialog, r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let marks = Shared::get(cx).bookmarks.snapshot();
    let paths: Vec<String> = marks.entries.iter().map(|l| l.path.to_string_lossy().into_owned()).collect();
    r.section(t("Bookmarks"));
    let help = t(
        "The GTK bookmarks, shared with the GTK file dialog and file managers such as Nautilus. Hiding an entry only affects filemar.",
    );
    if r.visible(&[t("Bookmarks"), help]) {
        let p = r.p;
        r.add(help_text(help, p));
    }
    // The bookmark's own label where it has one.
    let case = Shared::get(cx).platform.path_case();
    let mut shown = entries_of(&paths, PlaceList::Bookmarks, folder_name, s, case);
    for (entry, location) in shown.iter_mut().zip(&marks.entries) {
        entry.name = location.name.clone().into();
    }
    if shown.is_empty() {
        let empty = t("No bookmarks.");
        if r.visible(&[empty]) {
            let p = r.p;
            r.add(help_text(empty, p));
        }
    } else {
        let apply = ops::apply(Kind::Bookmarks, Rc::from(paths.clone()));
        let spec = ListSpec { id: "bookmarks", entries: &shown, reorder: true, remove_tip: t("Remove bookmark") };
        entries::rows(r, spec, apply, cx);
    }
    status_rows(d, r, PlaceList::Bookmarks, marks.error.clone(), cx);
    transfer_rows(d, r, PlaceList::Bookmarks, paths, cx);
}
