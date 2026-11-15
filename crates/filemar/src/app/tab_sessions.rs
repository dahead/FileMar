//! Applying the answers of the tab sessions dialog (its UI is ported with the dialogs) to the window and the
//! session: save, update, rename, delete, restore a deleted one, and open a saved session in a new window, added to
//! this window's tabs, or replacing them.

use super::Root;
use crate::dialogs::tab_sessions::{OpenMode, SessionAction};
use crate::shared::Shared;
use crate::windows::{self, TabBundle};
use filemar_core::session::SavedTabSession;
use gpui::{BorrowAppContext as _, Context, Window};

impl Root {
    /// Carries out `action`; returns true when the dialog should close.
    pub fn tab_session_action(&mut self, action: SessionAction, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut close = false;
        match action {
            SessionAction::Close => return true,
            SessionAction::Save(name) => {
                let saved = self.saved_tabs(name, cx);
                cx.update_global::<Shared, _>(|s, _| s.session.save_tab_session(saved));
            }
            SessionAction::Update(i) => {
                let name = Shared::get(cx).session.tab_sessions.get(i).map(|s| s.name.clone());
                let Some(name) = name else { return false };
                let saved = self.saved_tabs(name, cx);
                cx.update_global::<Shared, _>(|s, _| s.session.tab_sessions[i] = saved);
            }
            SessionAction::Rename(i, name) => cx.update_global::<Shared, _>(|s, _| {
                if let Some(session) = s.session.tab_sessions.get_mut(i) {
                    session.name = name;
                }
            }),
            SessionAction::Delete(i) => cx.update_global::<Shared, _>(|s, _| {
                if i < s.session.tab_sessions.len() {
                    s.session.tab_sessions.remove(i);
                }
            }),
            SessionAction::Restore(session) => {
                cx.update_global::<Shared, _>(|s, _| s.session.save_tab_session(session))
            }
            SessionAction::Open(i, mode) => {
                let saved = Shared::get(cx).session.tab_sessions.get(i).cloned();
                let Some(saved) = saved else { return false };
                let (mut tabs, groups, active) = saved.instantiate(&mut filemar_core::ids::new_id);
                // A saved session's shells start anew; a stale parked id must never take over another shell.
                for tab in &mut tabs {
                    tab.terminals.iter_mut().for_each(|t| t.live = 0);
                }
                let states = tabs.clone();
                let bundle = TabBundle { tabs, groups, active };
                match mode {
                    OpenMode::NewWindow => {
                        let id = self.id.clone();
                        cx.defer(move |cx| windows::open_bundle(bundle, Some(&id), None, cx));
                    }
                    OpenMode::Add => {
                        let end = self.tabs.tabs.len();
                        let ids = self.tabs.insert_bundle(bundle, end);
                        self.adopt_shells(&ids, &states, window, cx);
                    }
                    OpenMode::Replace | OpenMode::ReplaceConfirmed => {
                        let old: Vec<u64> = self.tabs.tabs.iter().map(|t| t.id).collect();
                        let end = self.tabs.tabs.len();
                        // The window's groups go with its tabs (groups without tabs too).
                        let keep: Vec<String> = bundle.groups.iter().map(|g| g.id.clone()).collect();
                        let ids = self.tabs.insert_bundle(bundle, end);
                        self.adopt_shells(&ids, &states, window, cx);
                        self.tabs.close_many(&old);
                        self.tabs.keep_groups(&keep);
                    }
                }
                self.activate_tab(self.tabs.active, window, cx);
                close = true;
            }
        }
        cx.update_global::<Shared, _>(|s, _| s.save_session());
        close
    }

    /// What "Replace tabs" would close beyond plain tabs – pinned tabs and running shells – as the question to ask
    /// first; `None` when nothing of that kind is open.
    pub(super) fn replace_question(&self) -> Option<String> {
        let pinned = self.tabs.tabs.iter().filter(|t| t.pinned).count();
        let shells: usize = self.tabs.tabs.iter().map(|t| t.terms.sessions.len()).sum();
        match (pinned, shells) {
            (0, 0) => None,
            (p, 0) => Some(filemar_core::tf!("Replacing also closes the pinned tabs ({}).", p)),
            (0, s) => Some(filemar_core::tf!("Replacing also ends the running shells ({}).", s)),
            (p, s) => Some(filemar_core::tf!(
                "Replacing also closes the pinned tabs ({}) and ends the running shells ({}).",
                p,
                s
            )),
        }
    }

    /// The window's tabs as a saved session named `name`.
    fn saved_tabs(&self, name: String, cx: &gpui::App) -> SavedTabSession {
        let bundle = self.live_bundle(cx);
        let saved =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        SavedTabSession { name, tabs: bundle.tabs, groups: bundle.groups, active_tab: bundle.active, saved }
    }
}
