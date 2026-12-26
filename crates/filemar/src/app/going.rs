//! Going somewhere in the active tab: a folder (recorded in its history), steps back or forward, the jobs view, a
//! folder in a new tab. The workspace owns it, since going changes the tabs; the other parts call it through
//! `WinCx::later`; a removed volume's tabs go to This PC (`leave_volume`). A saved search without a folder of its own
//! goes with the folder the active tab shows.

use super::part::{OwnTabs, WinCx, WindowRequest};
use super::workspace::Workspace;
use crate::list::Scope;
use crate::tabs::OpenTab;
use filemar_core::folder_view::Look;
use filemar_core::navigation::{HistoryDirection, HistoryStep};
use filemar_fs::path::ItemLocation;
use filemar_fs::path::Place;
use std::ffi::OsString;
use std::path::Path;

impl Workspace {
    /// Shows `place` in the active tab (recorded in its history).
    pub(super) fn go(&mut self, place: Place, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let place = super::saved_searches::opened_from(place, self.tabs.strip().active_tab().place(), wcx.cx);
        // A shell changes only into a folder on this computer: a virtual folder, a server's folder or one inside an
        // archive opens in a new tab, the shell stays as it is.
        let local = place.local_folder().cloned();
        if local.is_none() && self.tabs.strip().active_tab().kind() == crate::tabs::TabKind::Shells {
            let group = self.tabs.strip().active_tab().group().cloned();
            self.tabs.open(OpenTab::new(place).in_group(group));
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
        if self.tabs.strip().active_tab().kind() == crate::tabs::TabKind::Jobs || place == Place::Jobs {
            let case = filemar_platform::current().path_case();
            let from = self.current_step(wcx.cx);
            let tab = self.tabs.strip_mut().active_tab_mut();
            tab.history_mut().navigated(Some(&from), &HistoryStep::Place(place.clone()), case);
            self.show_in_tab(self.tabs.strip().active(), place);
            wcx.request(WindowRequest::Notify);
            return;
        }
        if let Some(pane) = self.active_pane() {
            pane.update(wcx.cx, |p, cx| p.navigate(place, cx));
        }
    }

    /// Selects the items named `names` in the active list (once it shows them).
    pub(super) fn select_names(&mut self, names: Vec<OsString>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        if let Some(list) = self.active_list() {
            list.update(wcx.cx, |l, _| l.reselect_names(names));
        }
    }

    /// Opens `paths` in the active list as a double click would.
    pub(super) fn open_files(&mut self, paths: Vec<ItemLocation>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        if let Some(list) = self.active_list() {
            list.update(wcx.cx, |l, cx| {
                if l.place_is(Place::takes_items) {
                    let files = paths.iter().filter_map(ItemLocation::item_path).collect();
                    cx.emit(crate::list::ListEvent::View(filemar_view::view_cx::ViewEvent::Opened(files)));
                }
                l.open_files(paths);
            });
        }
    }

    /// The step of its history the active tab is on: what its list says (the typed search whose results it shows,
    /// or its place), else its place.
    fn current_step(&self, cx: &gpui::App) -> HistoryStep {
        let tab = self.tabs.strip().active_tab();
        let step = tab.content().list().and_then(|list| list.read(cx).history_step());
        step.unwrap_or_else(|| HistoryStep::Place(tab.place().clone()))
    }

    /// `steps` steps back or forward in the active tab's history: a place, or a search whose results come back.
    pub(super) fn history_jump(&mut self, direction: HistoryDirection, steps: usize, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let mut current = self.current_step(wcx.cx);
        let tab = self.tabs.strip_mut().active_tab_mut();
        let mut target = None;
        for _ in 0..steps.max(1) {
            let Some(next) = tab.history_mut().go(direction, current) else { break };
            current = next.clone();
            target = Some(next);
        }
        let Some(target) = target else { return };
        // Into or out of the jobs view: the tab swaps its list for the view or back (a search's step shows its folder).
        if tab.kind() == crate::tabs::TabKind::Jobs || *target.place() == Place::Jobs {
            self.show_in_tab(self.tabs.strip().active(), target.place().clone());
            self.tabs.mark_changed();
            wcx.request(WindowRequest::Notify);
            return;
        }
        let pane = tab.content().pane().cloned();
        tab.set_place(target.place().clone());
        if let Some(pane) = pane {
            pane.update(wcx.cx, |p, cx| p.show_step(target, direction, cx));
        }
        self.tabs.mark_changed();
        wcx.request(WindowRequest::Notify);
    }

    /// Shows the jobs view: the window's tab that shows it, else a new tab.
    pub(super) fn show_jobs(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let index = match self.tabs.strip().tabs().iter().position(|t| t.kind() == crate::tabs::TabKind::Jobs) {
            Some(index) => index,
            None => self.tabs.open(OpenTab::new(Place::Jobs)),
        };
        self.activate(index, wcx);
    }

    /// Opens `place` in a new tab where the setting `new_tab_position` says (right of the active one: in its group),
    /// in the background.
    pub(super) fn open_in_new_tab(&mut self, place: Place, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let place = super::saved_searches::opened_from(place, self.tabs.strip().active_tab().place(), wcx.cx);
        let group = self.tabs.strip().active_tab().group().cloned();
        self.tabs.open(OpenTab::new(place).in_group(group).behind());
        wcx.request(WindowRequest::Notify);
    }

    /// Every list of this window that showed the removed `volume` goes to This PC: the active tab, the tabs in the
    /// background and the other halves of split views.
    pub(super) fn leave_volume(&mut self, volume: &Path, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let case = filemar_platform::current().path_case();
        let active = self.tabs.strip().active();
        let mut changed = false;
        for (index, tab) in self.tabs.strip_mut().tabs_mut().enumerate() {
            // A folder on the volume, or one inside an archive file on it.
            if !tab.place().shell_folder().is_some_and(|folder| case.is_under(&folder, volume)) {
                continue;
            }
            match tab.content().pane().cloned() {
                // The active tab navigates (history, terminal); the others only show another folder.
                Some(pane) if index == active => pane.update(wcx.cx, |p, cx| p.navigate(Place::ThisPc, cx)),
                Some(pane) => pane.update(wcx.cx, |p, cx| p.show_folder(Place::ThisPc, cx)),
                // Its list does not exist yet: it starts in This PC.
                None => {}
            }
            if index != active {
                tab.set_place(Place::ThisPc);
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
        folder: Place,
        scope: Scope,
        query: &str,
        wcx: &mut WinCx<'_, '_, OwnTabs>,
    ) {
        let group = self.tabs.strip().active_tab().group().cloned();
        let index = self.tabs.open(OpenTab::new(folder).in_group(group));
        self.activate(index, wcx);
        if let Some(pane) = self.active_pane() {
            pane.update(wcx.cx, |p, cx| p.search_here(scope, query, cx));
        }
    }

    /// Like a browser's middle click: `place` opens in a new tab behind the current one, browsing on in the look
    /// `look` of the list it came from.
    pub(super) fn open_behind(&mut self, place: Place, look: Look) {
        self.tabs.open(OpenTab::new(place).behind().with_look(Some(look)));
    }
}
