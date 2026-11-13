//! The window's side of the process level (`crate::runner`): folders opened from outside (command line, another
//! instance), quitting, going into the tray, and tabs leaving the window with their running shells parked so the
//! window receiving them takes them over.

use super::Root;
use crate::windows::TabBundle;
use filemar_core::session::{TabState, WindowSession};
use gpui::{Context, Window};
use std::path::PathBuf;

impl Root {
    /// A folder opened from outside (command line, another instance): activates the tab showing it, or opens one
    /// at the end, and selects `select` once the folder is read (a filter in that tab is cleared, so it shows).
    pub fn show_from_outside(
        &mut self,
        folder: PathBuf,
        select: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let case = crate::shared::Shared::get(cx).platform.path_case();
        let key = folder.to_string_lossy().into_owned();
        let showing = self.tabs.tabs.iter().position(|t| {
            let shown = t.list.as_ref().map_or(t.path.clone(), |l| l.read(cx).folder().to_path_buf());
            !t.terms.shell_tab && case.eq(&shown.to_string_lossy(), &key)
        });
        let Some(index) = showing else {
            let end = self.tabs.tabs.len();
            let index = self.tabs.open(folder, Some(end), None, true);
            self.tabs.tabs[index].pending_select = select;
            self.activate_tab(index, window, cx);
            return;
        };
        let list = self.tabs.tabs[index].list.clone();
        match list {
            Some(list) => list.update(cx, |list, cx| list.show_from_outside(folder, select, cx)),
            None => self.tabs.tabs[index].pending_select = select,
        }
        self.activate_tab(index, window, cx);
    }

    /// The user wants to quit (menu, shortcut, last window closed): quits, or asks first while file operations run.
    pub fn request_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let running = crate::ops::Operations::get(cx).active_count();
        crate::runner::ask_exit(self, running, window, cx);
    }

    /// Minimize: into the tray when the setting says so, else the usual minimize.
    pub(super) fn minimize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if crate::runner::minimize_to_tray(cx) {
            self.hide_to_tray(window, cx);
        } else {
            window.minimize_window();
        }
    }

    /// The window goes into the tray: it closes with its state kept (shells parked) and opens again from there.
    pub(super) fn hide_to_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.moving_session(cx);
        crate::runner::hide_window(session, &self.id, cx);
        window.remove_window();
    }

    /// The window's state with its running shells parked (the window goes away, its tabs live on elsewhere).
    pub(super) fn moving_session(&mut self, cx: &mut Context<Self>) -> WindowSession {
        let mut session = self.window_session(cx);
        for (state, tab) in session.tabs.iter_mut().zip(&mut self.tabs.tabs) {
            tab.terms.park(state, cx);
            super::file_tab::park_file_view(tab, state, cx);
        }
        session
    }

    /// Parks the running shells of the tabs `ids` (all with `None`) in the tabs' saved state, so the bundle made of
    /// them carries the shells to the window receiving it (a tab without shells gets its saved terminals cleared).
    fn park_shells(&mut self, ids: Option<&[u64]>, cx: &mut Context<Self>) {
        for tab in &mut self.tabs.tabs {
            if ids.is_some_and(|ids| !ids.contains(&tab.id)) {
                continue;
            }
            let mut saved = std::mem::take(&mut tab.saved);
            tab.terms.park(&mut saved, cx);
            super::file_tab::park_file_view(tab, &mut saved, cx);
            // The list's current view and sort order go along.
            if let Some(list) = &tab.list {
                let list = list.read(cx);
                (tab.view, saved.sort) = (Some(list.mode()), Some(list.sort()));
                saved.sort_plugin = list.plugin_sort().map(str::to_owned);
            }
            tab.saved = saved;
        }
    }

    /// Removes the tabs `ids` as a bundle for another window, their shells parked.
    pub(super) fn take_moving(&mut self, ids: &[u64], cx: &mut Context<Self>) -> TabBundle {
        self.park_shells(Some(ids), cx);
        self.tabs.take_bundle(ids)
    }

    /// Every tab as a bundle for another window (this window closes), their shells parked.
    pub(super) fn take_all_moving(&mut self, cx: &mut Context<Self>) -> TabBundle {
        self.park_shells(None, cx);
        self.tabs.bundle()
    }

    /// Takes over the parked shells of tabs that arrived from another window (`states` in the order of `ids`).
    pub(super) fn adopt_shells(
        &mut self,
        ids: &[u64],
        states: &[TabState],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.adopt_file_views(ids, states, window, cx);
        for (id, state) in ids.iter().zip(states) {
            if state.terminals.is_empty() {
                continue;
            }
            let terms = crate::terminal::tab::TabTerminals::restore(state, cx);
            for s in &terms.sessions {
                self.watch_session(s, window, cx);
            }
            if let Some(tab) = self.tabs.tabs.iter_mut().find(|t| t.id == *id) {
                tab.terms = terms;
            }
        }
    }
}
