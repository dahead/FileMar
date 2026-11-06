//! Applying the answers of the tab sessions dialog (`dialogs::tab_sessions`) to the window and the session.

use super::{App, Request, Shared, TabBundle};
use crate::dialogs::tab_sessions::{OpenMode, SessionAction};
use filemar_core::session::SavedTabSession;

impl App {
    /// Carries out `action`; returns true when the dialog should close.
    pub(super) fn tab_session_action(&mut self, action: SessionAction, shared: &mut Shared) -> bool {
        let sessions = &mut shared.session.tab_sessions;
        match action {
            SessionAction::Close => return true,
            SessionAction::Save(name) => {
                let saved = self.saved_tabs(name);
                shared.session.save_tab_session(saved);
            }
            SessionAction::Update(i) => {
                let Some(name) = sessions.get(i).map(|s| s.name.clone()) else { return false };
                sessions[i] = self.saved_tabs(name);
            }
            SessionAction::Rename(i, name) => {
                if let Some(s) = sessions.get_mut(i) {
                    s.name = name;
                }
            }
            SessionAction::Delete(i) => {
                if i < sessions.len() {
                    sessions.remove(i);
                }
            }
            SessionAction::Restore(session) => shared.session.save_tab_session(session),
            SessionAction::Open(i, mode) => {
                let Some(saved) = sessions.get(i) else { return false };
                let (tabs, groups, active) = saved.instantiate(&mut filemar_core::ids::new_id);
                let bundle = TabBundle { tabs, groups, active };
                match mode {
                    OpenMode::NewWindow => shared.requests.push(Request::NewWindow(bundle)),
                    OpenMode::Add => {
                        let end = self.tabs.tabs.len();
                        self.tabs.insert_bundle(bundle, end);
                    }
                    OpenMode::Replace => {
                        // The old tabs are closed like any tab, so "Reopen closed tab" brings them back.
                        let old: Vec<u64> = self.tabs.tabs.iter().map(|t| t.id).collect();
                        let end = self.tabs.tabs.len();
                        self.tabs.insert_bundle(bundle, end);
                        self.tabs.close_many(&old);
                    }
                }
                shared.save_session();
                return true;
            }
        }
        shared.save_session();
        false
    }

    /// The window's tabs as a saved session named `name`.
    fn saved_tabs(&self, name: String) -> SavedTabSession {
        let bundle = self.tabs.bundle();
        let saved =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        SavedTabSession { name, tabs: bundle.tabs, groups: bundle.groups, active_tab: bundle.active, saved }
    }
}
