//! The workspace's tab views: each shown tab's file list or jobs view, made the first time the tab is shown (restored
//! tabs load lazily), the subscriptions to the lists, the keyboard for a view a tab swapped in, and the saved
//! searches' renames that tabs not shown yet follow. A part of the workspace: it works on the tabs the workspace
//! hands it.

use super::part::{WinCx, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::list::{ListEvent, ListPane};
use crate::tabs::TabId;
use crate::tabs::Tabs;
use filemar_fs::path::Place;
use filemar_fs::search::SavedSearchId;
use gpui::{App, AppContext as _, Subscription};
use std::path::PathBuf;

pub(super) struct TabViews {
    /// Subscriptions to the tabs' lists, by tab id.
    list_subs: Vec<(TabId, Subscription)>,
    /// The active tab swapped its list for the jobs view or back: the new one takes the focus once it exists.
    refocus: bool,
    /// The settings version and the saved searches (id, name) as last seen: a rename moves tabs not shown yet.
    searches_seen: (u64, Vec<(SavedSearchId, String)>),
}

impl Default for TabViews {
    fn default() -> Self {
        Self { list_subs: Vec::new(), refocus: false, searches_seen: (u64::MAX, Vec::new()) }
    }
}

impl TabViews {
    /// Shows tab `index`, creating its view on first show; it takes the keyboard.
    pub(super) fn activate(&mut self, tabs: &mut Tabs, index: usize, wcx: &mut WinCx<'_, '_>) {
        tabs.strip_mut().activate(index);
        self.ensure(tabs, wcx);
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
    }

    /// Creates the views of the active tab and its other half when they are shown for the first time; the new one
    /// takes the keyboard when the active tab swapped its view.
    pub(super) fn ensure(&mut self, tabs: &mut Tabs, wcx: &mut WinCx<'_, '_>) {
        self.ensure_view(tabs, tabs.strip().active(), wcx);
        if let Some(other) = tabs.other_half() {
            self.ensure_view(tabs, other, wcx);
        }
        if std::mem::take(&mut self.refocus) {
            wcx.request(WindowRequest::FocusList);
        }
    }

    fn ensure_view(&mut self, tabs: &mut Tabs, index: usize, wcx: &mut WinCx<'_, '_>) {
        let tab = tabs.strip_mut().tab_mut(index);
        // Shell tabs have no file list; the jobs view has its own view.
        if tab.is_jobs() {
            if tab.content().jobs().is_none() {
                tab.content_mut().set_jobs(wcx.cx.new(crate::jobs::JobsView::new));
            }
            return;
        }
        if tab.content().list().is_some() || tab.terms().shell_tab() {
            return;
        }
        let path = tab.path().to_path_buf();
        let id = tab.id();
        // An item to select once the folder is read (a folder opened from outside with `/select,`).
        let select = tab.content_mut().take_pending_select();
        // The look the tab had (restored, duplicated); a new tab starts with the defaults.
        let look = tab.saved().look.clone();
        let pane = ListPane::make(&super::view_host::HOST, wcx.cx, |pane, cx| {
            if let Some(look) = look {
                pane.set_tab_look(look, cx);
            }
            pane.show_folder(path, cx);
            pane.list().update(cx, |l, _| l.reselect_names(select.into_iter().collect()));
        });
        let list = pane.read(wcx.cx).list().clone();
        let sub = wcx.cx.subscribe_in(&list, wcx.window, move |root, _, event: &ListEvent, window, cx| {
            root.list_event(id, event, window, cx)
        });
        let observe = super::parts::observe_list(&pane, wcx.cx);
        self.list_subs.push((id, sub));
        self.list_subs.push((id, observe));
        tabs.strip_mut().tab_mut(index).content_mut().set_list(list, pane);
    }

    /// Before each frame: tabs not shown yet follow renamed saved searches, the shown tabs get their views, the
    /// subscriptions of closed tabs go.
    pub(super) fn before_frame(&mut self, tabs: &mut Tabs, wcx: &mut WinCx<'_, '_>) {
        self.follow_saved_renames(tabs, wcx.cx);
        self.ensure(tabs, wcx);
        let open = tabs.strip().tabs();
        self.list_subs.retain(|(id, _)| open.iter().any(|t| t.id() == *id));
    }

    /// Tab `index` shows `path` from scratch: its list or jobs view goes, the right one is made before the next
    /// frame ([`TabViews::ensure`]).
    pub(super) fn show_in_tab(&mut self, tabs: &mut Tabs, index: usize, path: PathBuf) {
        let tab = tabs.strip_mut().tab_mut(index);
        let id = tab.id();
        tab.set_path(path);
        tab.content_mut().clear_views();
        self.list_subs.retain(|(tab, _)| *tab != id);
        self.refocus |= index == tabs.strip().active();
    }

    /// A saved search was renamed (here, in another window or by undo): tabs not shown yet open it under its new
    /// name, and Back / Forward follow it (shown views follow on their own). Runs every frame: compares a version.
    fn follow_saved_renames(&mut self, tabs: &mut Tabs, cx: &App) {
        let renamed = self.renamed_searches(cx);
        let case = filemar_platform::current().path_case();
        let mut changed = false;
        for (from, to) in renamed {
            for tab in tabs.strip_mut().tabs_mut() {
                tab.history_mut().moved(&from, &to, case);
                if tab.content().list().is_none() && tab.path() == from {
                    tab.set_path(to.clone());
                    changed = true;
                }
            }
        }
        if changed {
            tabs.mark_changed();
        }
    }

    /// The saved searches renamed since the last call as (old, new) paths. Compares the settings version first.
    fn renamed_searches(&mut self, cx: &App) -> Vec<(PathBuf, PathBuf)> {
        let settings = SettingsStore::read(cx);
        if self.searches_seen.0 == SettingsStore::version(cx) {
            return Vec::new();
        }
        let now: Vec<(SavedSearchId, String)> =
            settings.search.saved_searches.iter().map(|s| (s.id, s.name.clone())).collect();
        let old = std::mem::replace(&mut self.searches_seen, (SettingsStore::version(cx), now)).1;
        let seen = &self.searches_seen.1;
        (old.iter())
            .filter_map(|(id, name)| {
                let (_, new) = seen.iter().find(|(i, n)| i == id && n != name)?;
                Some((Place::saved_search(name).into_path(), Place::saved_search(new).into_path()))
            })
            .collect()
    }
}
