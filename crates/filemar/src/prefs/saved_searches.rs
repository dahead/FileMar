//! The saved searches on the Navigation pane page ("Manage …" in the header menu of the navigation pane's section
//! opens it): each with its name and folder, Edit (the search's dialog), up / down and dragging, remove with Undo,
//! and "New saved search …". The dialog belongs to the window: the settings close for it and open again here
//! afterwards, through a [`SavedSearchHost`] the window provides.

use super::dialog::SettingsDialog;
use super::favorites::entries::{self, Entry, ListSpec, Op};
use super::page::SAVED_SEARCHES_SECTION;
use super::parts::saved::{remove, restore};
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::widgets::button;
use crate::widgets::controls::{help_text, link};
use filemar_core::settings::Settings;
use filemar_fs::search::SavedSearchId;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::theme::metrics as m;
use gpui::{Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};
use std::rc::Rc;

/// Settings → Navigation pane → Saved searches.
pub(crate) fn rows(d: &mut SettingsDialog, r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let p = r.p();
    r.section(SAVED_SEARCHES_SECTION);
    let help = t("prefs.saved_searches_help");
    if r.visible(&[t(SAVED_SEARCHES_SECTION), help]) {
        r.add(help_text(help, p));
    }
    let shown: Vec<Entry<_>> = (s.search.saved_searches.iter())
        .map(|x| Entry { key: x.id, path: x.folder.clone(), name: x.name.clone().into(), hidden: false })
        .collect();
    if shown.is_empty() {
        let empty = t("prefs.no_saved_searches");
        if r.visible(&[empty]) {
            r.add(help_text(empty, p));
        }
    } else {
        let host = d.hosts().saved_search.clone();
        let apply: entries::Apply<SavedSearchId> = Rc::new(move |op, d, window, cx| {
            match op {
                Op::Move(id, to) => SettingsStore::update(cx, |s| {
                    let list = &mut s.search.saved_searches;
                    if let Some(from) = list.iter().position(|x| x.id == id)
                        && to < list.len()
                    {
                        let search = list.remove(from);
                        list.insert(to, search);
                    }
                }),
                Op::Remove(id) => d.parts_mut().saved_removed = remove(id, cx),
                Op::Edit(id) => {
                    let searches = &SettingsStore::read(cx).search.saved_searches;
                    let name = searches.iter().find(|x| x.id == id).map(|x| x.name.clone());
                    if let (Some(host), Some(name)) = (host.clone(), name) {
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
            editable: d.hosts().saved_search.is_some(),
        };
        entries::rows(r, spec, apply, cx);
    }
    if let Some(removed) = &d.parts().saved_removed {
        let undo = link("saved-searches-undo", t("common.undo"), p).on_click(cx.listener(|this, _, _, cx| {
            if let Some(removed) = this.parts_mut().saved_removed.take() {
                restore(removed, cx);
            }
            cx.notify();
        }));
        let text = tf!("prefs.removed", removed.name());
        r.add(div().flex().items_center().gap(px(m::SETTINGS_SPACE_M)).child(help_text(text, p)).child(undo));
    }
    let Some(host) = d.hosts().saved_search.clone() else { return };
    let label = Command::get(Cmd::NewSavedSearch).text();
    if r.visible(&[label]) {
        let new = button("saved-search-new", label, p).on_click(move |_, window, cx| host.edit(None, window, cx));
        r.add(div().flex().pt(px(m::SETTINGS_SPACE_S)).child(new));
    }
}
