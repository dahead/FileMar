//! The saved searches on the Navigation pane page ("Manage …" in the header menu of the navigation pane's section
//! opens it): each with its name and folder, Edit (the search's dialog), up / down and dragging, remove with Undo,
//! and "New saved search …". The dialog belongs to the window: the settings close for it and open again here
//! afterwards, through a [`SavedSearchHost`] the window provides (`app/saved_searches.rs`).

use super::SettingsDialog;
use super::favorites::entries::{self, Entry, ListSpec, Op};
use super::rows::{Rows, update_settings};
use crate::commands::{Cmd, Command};
use crate::theme::metrics as m;
use crate::widgets::button;
use crate::widgets::controls::{help_text, link};
use filemar_core::settings::Settings;
use filemar_fs::search::SavedSearch;
use filemar_i18n::t;
use filemar_i18n::tf;
use gpui::{App, Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px};
use std::rc::Rc;

/// What the saved searches' list needs from the window.
pub(crate) trait SavedSearchHost {
    /// The dialog of the saved search `name`, or of a new one (`None`); the settings open again when it closes.
    fn edit(&self, name: Option<String>, window: &mut Window, cx: &mut App);
}

/// A search the user removed here, for "Undo".
pub(crate) struct Removed {
    search: SavedSearch,
    index: usize,
}

/// Settings → Navigation pane → Saved searches.
pub(crate) fn rows(d: &mut SettingsDialog, r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let p = r.p;
    r.section(super::SAVED_SEARCHES_SECTION);
    let help = t("prefs.saved_searches_help");
    if r.visible(&[t(super::SAVED_SEARCHES_SECTION), help]) {
        r.add(help_text(help, p));
    }
    let shown: Vec<Entry> = (s.saved_searches.iter())
        .map(|x| Entry { path: x.folder.clone(), name: x.name.clone().into(), hidden: false })
        .collect();
    if shown.is_empty() {
        let empty = t("prefs.no_saved_searches");
        if r.visible(&[empty]) {
            r.add(help_text(empty, p));
        }
    } else {
        let names: Rc<[String]> = s.saved_searches.iter().map(|x| x.name.clone()).collect();
        let host = d.saved_search_host.clone();
        let apply: entries::Apply = Rc::new(move |op, d, window, cx| {
            match op {
                Op::Move(from, to) => update_settings(cx, |s| {
                    let list = &mut s.saved_searches;
                    if from < list.len() && to < list.len() {
                        let search = list.remove(from);
                        list.insert(to, search);
                    }
                }),
                Op::Remove(i) => d.saved_removed = remove(i, cx),
                Op::Edit(i) => {
                    if let (Some(host), Some(name)) = (host.clone(), names.get(i).cloned()) {
                        // The host closes the settings: after this update of theirs.
                        window.defer(cx, move |window, cx| host.edit(Some(name), window, cx));
                    }
                }
                Op::Show(..) => {}
            }
            cx.notify();
        });
        let spec = ListSpec {
            id: "saved-searches",
            entries: &shown,
            reorder: true,
            remove_tip: t("prefs.remove_saved_search"),
            hideable: false,
            editable: d.saved_search_host.is_some(),
        };
        entries::rows(r, spec, apply, cx);
    }
    if let Some(removed) = &d.saved_removed {
        let undo = link("saved-searches-undo", t("common.undo"), p).on_click(cx.listener(|this, _, _, cx| {
            if let Some(removed) = this.saved_removed.take() {
                restore(removed, cx);
            }
            cx.notify();
        }));
        let text = tf!("prefs.removed", removed.search.name);
        r.add(div().flex().items_center().gap(px(m::SETTINGS_SPACE_M)).child(help_text(text, p)).child(undo));
    }
    let Some(host) = d.saved_search_host.clone() else { return };
    let label = Command::get(Cmd::NewSavedSearch).text();
    if r.visible(&[label]) {
        let new = button("saved-search-new", label, p).on_click(move |_, window, cx| host.edit(None, window, cx));
        r.add(div().flex().pt(px(m::SETTINGS_SPACE_S)).child(new));
    }
}

/// Removes the search at `index`.
fn remove(index: usize, cx: &mut App) -> Option<Removed> {
    let mut removed = None;
    update_settings(cx, |s| {
        if index < s.saved_searches.len() {
            removed = Some(Removed { search: s.saved_searches.remove(index), index });
        }
    });
    removed
}

/// Puts a removed search back where it was (unless one with its id came back meanwhile).
fn restore(removed: Removed, cx: &mut App) {
    update_settings(cx, move |s| {
        let list = &mut s.saved_searches;
        if !list.iter().any(|x| x.id == removed.search.id) {
            list.insert(removed.index.min(list.len()), removed.search);
        }
    });
}
