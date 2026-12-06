//! The favorites on the Navigation pane page: the list of the navigation pane's Favorites section ("Manage …" in its header menu opens
//! it), folders and files in one order. Every entry can be shown or hidden in the pane (it stays in the list),
//! removed (with Undo) and moved with the arrows or by dragging; the list is exported to and imported from a text
//! file with one path per line, and the folders pinned in the system's file manager can be imported.

pub(crate) mod entries;
mod ops;
mod transfer;

use super::dialog::SettingsDialog;
use super::page::SettingsSection;
use super::parts::favorites::restore;
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::button;
use crate::widgets::controls::{disabled_button, help_text, link};
use entries::{Entry, ListSpec};
use filemar_core::navigation::{Favorite, FavoriteTarget};
use filemar_core::settings::Settings;
use filemar_fs::search::SavedSearch;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::notice::Severity;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::metrics as m;
use gpui::{Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};

/// The name an entry shows: a folder's title (a saved search's from `saved`), a file's name.
fn name(favorite: &Favorite, saved: &[SavedSearch]) -> String {
    match favorite.target() {
        FavoriteTarget::File(path) => path.name().map_or_else(|| path.to_string(), |n| n.into_owned()),
        FavoriteTarget::Folder(place) => filemar_ui_base::place_label::PlaceLabel::label(place, saved).into_owned(),
    }
}

/// Settings → Favorites.
pub(crate) fn favorites(d: &mut SettingsDialog, r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let p = r.p();
    r.section_of(SettingsSection::Favorites);
    let help = t("prefs.add_folders_files_add");
    if r.visible(&[t("common.favorites"), help]) {
        r.add(help_text(help, p));
    }
    let case = filemar_platform::current().path_case();
    let shown: Vec<Entry<_>> = s
        .navigation
        .favorites
        .iter()
        .map(|f| Entry {
            key: f.id(),
            path: f.target().to_string(),
            name: name(f, &s.search.saved_searches).into(),
            hidden: !s.navigation.favorites.is_shown(f.target(), case),
        })
        .collect();
    let paths: Vec<String> = shown.iter().map(|e| e.path.clone()).collect();
    if shown.is_empty() {
        let empty = t("prefs.no_favorites");
        if r.visible(&[empty]) {
            r.add(help_text(empty, p));
        }
    } else {
        let apply = ops::apply();
        let spec = ListSpec {
            id: "favorites",
            entries: &shown,
            reorder: true,
            remove_tip: t("common.remove_favorites"),
            hideable: true,
            editable: false,
        };
        entries::rows(r, spec, apply, cx);
    }
    status_rows(d, r, cx);
    transfer_rows(d, r, paths, cx);
}

/// "Removed …  Undo" and the last result, below the entries.
fn status_rows(d: &mut SettingsDialog, r: &mut Rows, cx: &mut Context<SettingsDialog>) {
    let p = r.p();
    if let Some(removed) = d.parts().favorites.removed() {
        let undo = link("favorites-undo", t("common.undo"), p).on_click(cx.listener(|this, _, _, cx| {
            if let Some(removed) = this.parts_mut().favorites.take_removed() {
                restore(&removed, cx);
            }
            cx.notify();
        }));
        let text = tf!("prefs.removed", name(&removed.favorite, &SettingsStore::read(cx).search.saved_searches));
        r.add(div().flex().items_center().gap(px(m::SETTINGS_SPACE_M)).child(help_text(text, p)).child(undo));
    }
    if let Some(shown) = d.parts().favorites.message() {
        let color = match shown.severity {
            Severity::Error => Tone::Error.color(p),
            Severity::Info => p.text_secondary,
        };
        r.add(help_text(shown.text.to_string(), p).text_color(color));
    }
}

/// The section with "Import …", "Export …" (`paths`: what an export writes) and "Import from the system".
fn transfer_rows(d: &mut SettingsDialog, r: &mut Rows, paths: Vec<String>, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.import_export"));
    let help = t("prefs.plain_text_file_one");
    let system = t("prefs.import_system_adds_folders");
    let labels = [t("prefs.import_dialog"), t("prefs.export_dialog"), t("prefs.import_system")];
    if !r.visible(&[t("prefs.import_export"), labels[0], labels[1], labels[2], help, system]) {
        return;
    }
    let p = r.p();
    r.add(help_text(help, p));
    r.add(help_text(system, p));
    let mut line = div().flex().items_center().gap(px(m::SETTINGS_SPACE_M));
    if d.parts().favorites.busy() {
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
