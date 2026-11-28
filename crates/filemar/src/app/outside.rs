//! The window's side of the process level (`crate::runner`): folders opened from outside (command line, another
//! instance), quitting, going into the tray, and tabs leaving the window with their running shells parked so the
//! window receiving them takes them over.

use super::Root;
use crate::window_list::TabBundle;
use filemar_core::session::WindowSession;
use gpui::{AppContext as _, Context, Window};
use std::path::PathBuf;

impl Root {
    /// A folder opened from outside (command line, another instance): activates the tab showing it, or opens one
    /// at the end, and selects `select` once the folder is read (a filter in that tab is cleared, so it shows).
    pub(crate) fn show_from_outside(
        &mut self,
        folder: PathBuf,
        select: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let case = filemar_platform::current().path_case();
        let showing = self.tabs.strip().tabs().iter().position(|t| {
            let shown = t.content().list().map_or(t.path().to_path_buf(), |l| l.read(cx).folder().to_path_buf());
            t.shows_folder() && case.same_path(&shown, &folder)
        });
        let Some(index) = showing else {
            let end = self.tabs.strip().tabs().len();
            let index = self.tabs.open(folder, Some(end), None, true);
            self.tabs.strip_mut().tab_mut(index).content_mut().set_pending_select(select);
            self.activate_tab(index, window, cx);
            return;
        };
        let list = self.tabs.strip().tabs()[index].content().list().cloned();
        match list {
            Some(list) => list.update(cx, |list, cx| list.show_from_outside(folder, select, cx)),
            None => self.tabs.strip_mut().tab_mut(index).content_mut().set_pending_select(select),
        }
        self.activate_tab(index, window, cx);
    }

    /// The user wants to quit (menu, shortcut, last window closed): quits, or asks first while file operations run
    /// ("Quit when finished" or "Cancel and quit").
    pub(crate) fn request_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let running = crate::ops::Operations::get(cx).tasks().active_count();
        let process = crate::window_list::process(cx);
        if running == 0 {
            process.quit(cx);
            return;
        }
        let confirm = cx.new(|cx| crate::dialogs::confirm::Confirm::exit_while_busy(running, cx));
        self.open_confirm(
            confirm,
            move |_, answer, _, cx| match answer {
                0 => process.exit_when_done(cx),
                1 => process.cancel_and_quit(cx),
                _ => {}
            },
            window,
            cx,
        );
    }

    /// The window goes into the tray: it closes with its state kept (shells parked) and opens again from there.
    pub(super) fn hide_to_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.moving_session(cx);
        crate::window_list::process(cx).hide_window(session, &self.id, cx);
        window.remove_window();
    }

    /// The window's state with its running shells parked (the window goes away, its tabs live on elsewhere).
    pub(super) fn moving_session(&mut self, cx: &mut Context<Self>) -> WindowSession {
        let mut session = self.window_session(cx);
        for (state, tab) in session.tabs.iter_mut().zip(self.tabs.strip_mut().tabs_mut()) {
            tab.terms_mut().park(state, cx);
        }
        session
    }

    /// Parks the running shells of the tabs `ids` (all with `None`) in the tabs' saved state, so the bundle made of
    /// them carries the shells to the window receiving it (a tab without shells gets its saved terminals cleared).
    fn park_shells(&mut self, ids: Option<&[u64]>, cx: &mut Context<Self>) {
        for tab in self.tabs.strip_mut().tabs_mut() {
            if ids.is_some_and(|ids| !ids.contains(&tab.id())) {
                continue;
            }
            let mut saved = std::mem::take(tab.saved_mut());
            tab.terms_mut().park(&mut saved, cx);
            *tab.saved_mut() = saved;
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
        crate::tabs::session::bundle(&self.tabs)
    }

    /// Takes over the parked shells of the tabs `ids` that arrived from another window.
    pub(super) fn adopt_shells(&mut self, ids: &[u64], window: &mut Window, cx: &mut Context<Self>) {
        self.restore_terminals(Some(ids), window, cx);
    }
}
