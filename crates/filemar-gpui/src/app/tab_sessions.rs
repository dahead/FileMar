//! Applying the answers of the tab sessions dialog (its UI is ported with the dialogs) to the window and the
//! session: save, update, rename, delete, restore a deleted one, and open a saved session in a new window, added to
//! this window's tabs, or replacing them.

use super::Root;
use crate::shared::Shared;
use crate::windows::{self, TabBundle};
use filemar_core::session::SavedTabSession;
use gpui::{BorrowAppContext as _, Context, Window};

/// How a saved tab session opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    NewWindow,
    /// Its tabs are added to this window's tabs.
    Add,
    /// Its tabs replace this window's tabs (the old ones can be reopened as closed tabs).
    Replace,
}

/// What the tab sessions dialog asks for.
#[derive(Clone, Debug)]
pub enum SessionAction {
    Close,
    Save(String),
    Update(usize),
    Rename(usize, String),
    Delete(usize),
    /// Brings back a deleted session (undo).
    Restore(SavedTabSession),
    Open(usize, OpenMode),
}

impl Root {
    /// Carries out `action`; returns true when the dialog should close.
    pub fn tab_session_action(&mut self, action: SessionAction, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut close = false;
        match action {
            SessionAction::Close => return true,
            SessionAction::Save(name) => {
                let saved = self.saved_tabs(name);
                cx.update_global::<Shared, _>(|s, _| s.session.save_tab_session(saved));
            }
            SessionAction::Update(i) => {
                let name = Shared::get(cx).session.tab_sessions.get(i).map(|s| s.name.clone());
                let Some(name) = name else { return false };
                let saved = self.saved_tabs(name);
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
                let (tabs, groups, active) = saved.instantiate(&mut filemar_core::ids::new_id);
                let bundle = TabBundle { tabs, groups, active };
                match mode {
                    OpenMode::NewWindow => {
                        let id = self.id.clone();
                        cx.defer(move |cx| windows::open_bundle(bundle, Some(&id), None, cx));
                    }
                    OpenMode::Add => {
                        let end = self.tabs.tabs.len();
                        self.tabs.insert_bundle(bundle, end);
                    }
                    OpenMode::Replace => {
                        let old: Vec<u64> = self.tabs.tabs.iter().map(|t| t.id).collect();
                        let end = self.tabs.tabs.len();
                        self.tabs.insert_bundle(bundle, end);
                        self.tabs.close_many(&old);
                    }
                }
                self.activate_tab(self.tabs.active, window, cx);
                close = true;
            }
        }
        cx.update_global::<Shared, _>(|s, _| s.save_session());
        close
    }

    /// The window's tabs as a saved session named `name`.
    fn saved_tabs(&self, name: String) -> SavedTabSession {
        let bundle = self.tabs.bundle();
        let saved =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        SavedTabSession { name, tabs: bundle.tabs, groups: bundle.groups, active_tab: bundle.active, saved }
    }

    /// "Tab sessions …": opens the dialog (filled in by the dialogs port, which calls [`Root::tab_session_action`]).
    pub(super) fn open_tab_sessions(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}
}
