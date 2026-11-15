//! Settings → Favorites: the list of the navigation pane's Favorites section ("Manage …" in its header menu opens
//! it), folders and files in one order. Every entry can be shown or hidden in the pane (it stays in the list),
//! removed (with Undo) and moved with the arrows or by dragging; the list is exported to and imported from a text
//! file with one path per line, and the folders pinned in the system's file manager can be imported.

mod entries;
mod ops;
pub mod transfer;

use super::SettingsDialog;
use super::rows::Rows;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::button;
use crate::widgets::controls::{disabled_button, error_color, help_text, link};
use entries::{Entry, ListSpec};
use filemar_core::i18n::t;
use filemar_core::places::{Favorite, is_hidden};
use filemar_core::settings::Settings;
use filemar_core::tf;
use gpui::{Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};
use std::path::Path;
use std::rc::Rc;
use transfer::Done;

#[derive(Default)]
pub struct FavoritesPage {
    /// An import or export is running.
    busy: bool,
    /// The last result: text, whether it is an error.
    message: Option<(String, bool)>,
    /// The last removed entry ("Undo").
    removed: Option<ops::Removed>,
}

impl FavoritesPage {
    fn start(&mut self) {
        self.busy = true;
        self.message = None;
    }

    /// An import or export finished.
    pub fn done(&mut self, done: Done, cx: &mut Context<SettingsDialog>) {
        self.busy = false;
        self.message = match done {
            Done::Exported(path, n) => Some((tf!("{} entries saved to {}", n, path.display()), false)),
            Done::Imported(favorites) => {
                let total = favorites.len();
                let text = match (total, ops::add(favorites, cx)) {
                    (0, _) => t("No paths found.").to_owned(),
                    (_, 0) => t("All of them are in the list already.").to_owned(),
                    (total, added) if added == total => tf!("{} entries added.", added),
                    (total, added) => tf!("{} entries added, {} were in the list already.", added, total - added),
                };
                Some((text, false))
            }
            Done::Failed(e) => Some((tf!("That did not work: {}", e), true)),
            Done::Canceled => None,
        };
    }
}

/// The name an entry shows: a folder's title, a file's name.
fn name(favorite: &Favorite) -> String {
    let path = Path::new(favorite.path());
    if favorite.is_file() {
        path.file_name().map_or_else(|| favorite.path().to_owned(), |n| n.to_string_lossy().into_owned())
    } else {
        crate::tabs::folder_title(path).into_owned()
    }
}

/// Settings → Favorites.
pub fn favorites(d: &mut SettingsDialog, r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let p = r.p;
    r.section(t("Favorites"));
    let help = t(
        "Add folders and files with “Add to favorites” in their context menu. Drag an entry or use the arrows to change the order.",
    );
    if r.visible(&[t("Favorites"), help]) {
        r.add(help_text(help, p));
    }
    let case = Shared::get(cx).platform.path_case();
    let shown: Vec<Entry> = s
        .favorites
        .iter()
        .map(|f| Entry {
            path: f.path().to_owned(),
            name: name(f).into(),
            hidden: is_hidden(&s.hidden_favorites, f.path(), case),
        })
        .collect();
    let paths: Vec<String> = shown.iter().map(|e| e.path.clone()).collect();
    if shown.is_empty() {
        let empty = t("No favorites.");
        if r.visible(&[empty]) {
            r.add(help_text(empty, p));
        }
    } else {
        let apply = ops::apply(Rc::from(paths.clone()));
        let spec = ListSpec { id: "favorites", entries: &shown, reorder: true, remove_tip: t("Remove from favorites") };
        entries::rows(r, spec, apply, cx);
    }
    status_rows(d, r, cx);
    transfer_rows(d, r, paths, cx);
}

/// "Removed …  Undo" and the last result, below the entries.
fn status_rows(d: &mut SettingsDialog, r: &mut Rows, cx: &mut Context<SettingsDialog>) {
    let p = r.p;
    if let Some(removed) = &d.favorites.removed {
        let undo = link("favorites-undo", t("Undo"), p).on_click(cx.listener(|this, _, _, cx| {
            if let Some(removed) = this.favorites.removed.take() {
                ops::restore(&removed, cx);
            }
            cx.notify();
        }));
        let text = tf!("Removed “{}”.", name(&removed.favorite));
        r.add(div().flex().items_center().gap(px(m::SETTINGS_SPACE_M)).child(help_text(text, p)).child(undo));
    }
    if let Some((text, is_error)) = d.favorites.message.clone() {
        r.add(help_text(text, p).text_color(if is_error { error_color(p) } else { p.text_secondary }));
    }
}

/// The section with "Import …", "Export …" (`paths`: what an export writes) and "Import from the system".
fn transfer_rows(d: &mut SettingsDialog, r: &mut Rows, paths: Vec<String>, cx: &mut Context<SettingsDialog>) {
    r.section(t("Import and export"));
    let help = t("A plain text file with one path per line. Importing adds what is missing and skips duplicates.");
    let system = t(
        "“Import from the system” adds the folders pinned in the system's file manager: Explorer's Quick access on Windows, the GTK bookmarks (Nautilus) on Linux.",
    );
    let labels = [t("Import …"), t("Export …"), t("Import from the system")];
    if !r.visible(&[t("Import and export"), labels[0], labels[1], labels[2], help, system]) {
        return;
    }
    let p = r.p;
    r.add(help_text(help, p));
    r.add(help_text(system, p));
    let mut line = div().flex().items_center().gap(px(m::SETTINGS_SPACE_M));
    if d.favorites.busy {
        for (id, label) in ["favorites-import", "favorites-export", "favorites-system"].into_iter().zip(labels) {
            line = line.child(disabled_button(id, label, p));
        }
    } else {
        line = line
            .child(button("favorites-import", labels[0], p).on_click(cx.listener(|this, _, _, cx| {
                transfer::import(this, cx);
            })))
            .child(button("favorites-export", labels[1], p).on_click(cx.listener(move |this, _, _, cx| {
                transfer::export(this, paths.clone(), cx);
            })))
            .child(button("favorites-system", labels[2], p).on_click(cx.listener(|this, _, _, cx| {
                transfer::import_system(this, cx);
            })));
    }
    r.add(line);
}
