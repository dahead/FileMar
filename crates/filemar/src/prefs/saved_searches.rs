//! The saved searches on the Navigation pane page ("Manage …" in the header menu of the navigation pane's section
//! opens it): each with its name and folder, Edit (the search's dialog), up / down and dragging, remove with Undo,
//! and "New saved search …". The dialog belongs to the window: the settings close for it and open again here
//! afterwards, through a [`SavedSearchHost`] the window provides.

use super::dialog::SettingsDialog;
use super::favorites::entries::{self, Entry, ListSpec, Op};
use super::page::SettingsSection;
use super::parts::Parts;
use super::parts::list_editor::ListEditor;
use super::record_rows::{EditedList, move_to, remove, undo_line};
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::widgets::button;
use crate::widgets::controls::help_text;
use filemar_core::records::RecordList;
use filemar_core::settings::Settings;
use filemar_fs::search::{SavedSearch, SavedSearchId};
use filemar_i18n::t;
use filemar_ui_base::theme::metrics as m;
use gpui::{Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};
use std::rc::Rc;

impl EditedList for SavedSearch {
    fn list(s: &mut Settings) -> &mut Vec<SavedSearch> {
        &mut s.search.saved_searches
    }

    fn editor(parts: &Parts) -> &ListEditor<SavedSearch> {
        &parts.saved_searches
    }

    fn editor_mut(parts: &mut Parts) -> &mut ListEditor<SavedSearch> {
        &mut parts.saved_searches
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// Settings → Navigation pane → Saved searches.
pub(crate) fn rows(d: &mut SettingsDialog, r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let p = r.p();
    r.section_of(SettingsSection::SavedSearches);
    let help = t("prefs.saved_searches_help");
    if r.visible(&[t(SettingsSection::SavedSearches.title()), help]) {
        r.add(help_text(help, p));
    }
    let shown: Vec<Entry<_>> = (s.search.saved_searches.iter())
        .map(|x| Entry {
            key: x.id,
            path: x
                .folder
                .folder()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_else(|| t("saved_search.shown_folder").to_owned()),
            name: x.name.clone().into(),
            hidden: false,
        })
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
                Op::Move(id, to) => move_to::<SavedSearch>(id, to, cx),
                Op::Remove(id) => remove::<SavedSearch>(d, id, cx),
                Op::Edit(id) => {
                    let known = SettingsStore::read(cx).search.saved_searches.by_id(id).is_some();
                    if let Some(host) = host.clone().filter(|_| known) {
                        // The host closes the settings: after this update of theirs.
                        window.defer(cx, move |window, cx| host.edit(Some(id), window, cx));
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
    undo_line::<SavedSearch>(d, r, "saved-searches-undo", cx);
    let Some(host) = d.hosts().saved_search.clone() else { return };
    let label = Command::get(Cmd::NewSavedSearch).text();
    if r.visible(&[label]) {
        let new = button("saved-search-new", label, p).on_click(move |_, window, cx| host.edit(None, window, cx));
        r.add(div().flex().pt(px(m::SETTINGS_SPACE_S)).child(new));
    }
}
