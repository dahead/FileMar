//! Going somewhere in the active tab: a folder (recorded in its history), steps back or forward, the jobs view, a
//! folder in a new tab. The workspace owns it, since going changes the tabs; the other parts call it through
//! `WinCx::later`; a removed volume's tabs go to This PC (`leave_volume`).

use super::part::{WinCx, WindowRequest};
use super::workspace::Workspace;
use crate::list::Scope;
use filemar_core::folder_view::Look;
use filemar_core::navigation::HistoryDirection;
use filemar_fs::path::Place;
use std::path::{Path, PathBuf};

impl Workspace {
    /// Shows `path` in the active tab (recorded in its history).
    pub(super) fn go(&mut self, path: PathBuf, wcx: &mut WinCx<'_, '_>) {
        // A shell changes only into a folder on this computer: a virtual folder, a server's folder or one inside an
        // archive opens in a new tab, the shell stays as it is.
        let local = crate::archive::place(path.clone()).local_folder().cloned();
        if local.is_none() && self.tabs.strip().active_tab().terms().shell_tab() {
            let group = self.tabs.strip().active_tab().group().cloned();
            self.tabs.open(path, None, group, true);
            wcx.request(WindowRequest::Notify);
            return;
        }
        // A shell tab has no list: its shell changes folder.
        if let Some(local) = local
            && self.shells().shell_tab_go(local, wcx.cx)
        {
            return;
        }
        // The jobs view becomes a folder tab, a folder tab the jobs view (its list or view is made before the next
        // frame), as with Back and Forward.
        if self.tabs.strip().active_tab().is_jobs() || crate::archive::kind_of(&path).is_jobs() {
            let case = filemar_platform::current().path_case();
            let tab = self.tabs.strip_mut().active_tab_mut();
            let from = tab.place().place().cloned();
            if let Some(to) = crate::archive::place_of(&path) {
                tab.history_mut().navigated(from.as_ref(), &to, case);
            }
            self.show_in_tab(self.tabs.strip().active(), path);
            wcx.request(WindowRequest::Notify);
            return;
        }
        if let Some(pane) = self.active_pane() {
            pane.update(wcx.cx, |p, cx| p.navigate(path, cx));
        }
    }

    /// Selects the items named `names` in the active list (once it shows them).
    pub(super) fn select_names(&mut self, names: Vec<String>, wcx: &mut WinCx<'_, '_>) {
        if let Some(list) = self.active_list() {
            list.update(wcx.cx, |l, _| l.reselect_names(names));
        }
    }

    /// Opens `paths` in the active list as a double click would.
    pub(super) fn open_files(&mut self, paths: Vec<PathBuf>, wcx: &mut WinCx<'_, '_>) {
        if let Some(list) = self.active_list() {
            list.update(wcx.cx, |l, cx| {
                if l.place_kind().takes_items() {
                    cx.emit(crate::list::ListEvent::Opened(paths.clone()));
                }
                l.open_files(paths);
            });
        }
    }

    /// `steps` steps back or forward in the active tab's history.
    pub(super) fn history_jump(&mut self, direction: HistoryDirection, steps: usize, wcx: &mut WinCx<'_, '_>) {
        let tab = self.tabs.strip_mut().active_tab_mut();
        let Some(mut current) = tab.place().place().cloned() else { return };
        let mut target = None;
        for _ in 0..steps.max(1) {
            let Some(next) = tab.history_mut().go(direction, current) else { break };
            current = next.clone();
            target = Some(next);
        }
        let Some(target) = target else { return };
        let jobs = target == Place::Jobs;
        let target = target.to_path();
        // Into or out of the jobs view: the tab swaps its list for the view or back.
        if tab.is_jobs() || jobs {
            self.show_in_tab(self.tabs.strip().active(), target);
            self.tabs.mark_changed();
            wcx.request(WindowRequest::Notify);
            return;
        }
        tab.set_path(target);
        let (path, pane) = (tab.path().to_path_buf(), tab.content().pane().cloned());
        if let Some(pane) = pane {
            pane.update(wcx.cx, |p, cx| p.show_folder(path, cx));
        }
        self.tabs.mark_changed();
        wcx.request(WindowRequest::Notify);
    }

    /// Shows the jobs view: the window's tab that shows it, else a new tab.
    pub(super) fn show_jobs(&mut self, wcx: &mut WinCx<'_, '_>) {
        let index = match self.tabs.strip().tabs().iter().position(|t| t.is_jobs()) {
            Some(index) => index,
            None => {
                let path = filemar_fs::path::Place::Jobs.to_path();
                self.tabs.open(path, None, None, true)
            }
        };
        self.activate(index, wcx);
    }

    /// Opens `path` in a new tab where the setting `new_tab_position` says (right of the active one: in its group),
    /// in the background.
    pub(super) fn open_in_new_tab(&mut self, path: PathBuf, wcx: &mut WinCx<'_, '_>) {
        let group = self.tabs.strip().active_tab().group().cloned();
        self.tabs.open(path, None, group, false);
        wcx.request(WindowRequest::Notify);
    }

    /// Every list of this window that showed the removed `volume` goes to This PC: the active tab, the tabs in the
    /// background and the other halves of split views.
    pub(super) fn leave_volume(&mut self, volume: &Path, wcx: &mut WinCx<'_, '_>) {
        let case = filemar_platform::current().path_case();
        let this_pc = || filemar_fs::path::Place::ThisPc.to_path();
        let active = self.tabs.strip().active();
        let mut changed = false;
        for (index, tab) in self.tabs.strip_mut().tabs_mut().enumerate() {
            if !case.is_under(tab.path(), volume) {
                continue;
            }
            match tab.content().pane().cloned() {
                // The active tab navigates (history, terminal); the others only show another folder.
                Some(pane) if index == active => pane.update(wcx.cx, |p, cx| p.navigate(this_pc(), cx)),
                Some(pane) => pane.update(wcx.cx, |p, cx| p.show_folder(this_pc(), cx)),
                // Its list does not exist yet: it starts in This PC.
                None => {}
            }
            if index != active {
                tab.set_path(this_pc());
            }
            changed = true;
        }
        if changed {
            self.tabs.mark_changed();
        }
        wcx.request(WindowRequest::Notify);
    }

    /// A search typed in a list goes on in a new tab next to the active one (in its group), on the same folder.
    pub(super) fn search_in_new_tab(
        &mut self,
        folder: PathBuf,
        scope: Scope,
        recursive: bool,
        query: &str,
        wcx: &mut WinCx<'_, '_>,
    ) {
        let group = self.tabs.strip().active_tab().group().cloned();
        let index = self.tabs.open(folder, None, group, true);
        self.activate(index, wcx);
        if let Some(pane) = self.active_pane() {
            pane.update(wcx.cx, |p, cx| p.search_here(scope, recursive, query, cx));
        }
    }

    /// Like a browser's middle click: `path` opens in a new tab behind the current one, browsing on in the look
    /// `look` of the list it came from.
    pub(super) fn open_behind(&mut self, path: PathBuf, look: Look) {
        let index = self.tabs.open(path, None, None, false);
        self.tabs.strip_mut().tab_mut(index).saved_mut().look = Some(look);
    }
}
