//! Tab sessions, the workspace's: opening the dialog (Tabs → Tab sessions) and carrying out its answers on the
//! window's tabs and the session: save, update, rename, delete, restore a deleted one, and open a saved session in a
//! new window, added to this window's tabs, or replacing them.

use super::dialog::{Ask, Kind};
use super::part::{WinCx, WindowRequest};
use super::workspace;
use super::workspace::Workspace;
use crate::app_state::session_store::SessionStore;
use crate::dialogs::tab_sessions::{OpenMode, SessionAction, TabSessions};
use crate::tabs::{TabId, TabScope};
use crate::window_list::{self, TabBundle};
use filemar_core::session::GroupId;
use filemar_core::session::{SavedTabSession, TabSessionId};
use filemar_fs::time::Timestamp;
use gpui::{AppContext as _, WeakEntity};

impl Workspace {
    /// Tabs → Tab sessions.
    pub(super) fn open_tab_sessions(&mut self, wcx: &mut WinCx<'_, '_>) {
        let tabs = self.tabs.strip().tabs().len();
        let window = &mut *wcx.window;
        let dialog = wcx.cx.new(|cx| TabSessions::new(tabs, window, cx));
        let weak = dialog.downgrade();
        let answer =
            move |w: &mut Workspace, e: &SessionAction, wcx: &mut WinCx<'_, '_>| w.session_answer(&weak, e, wcx);
        let ask = Ask::new(dialog, Kind::Other, true, |_| Some(SessionAction::Close), workspace::at, answer);
        wcx.request(WindowRequest::Dialog(ask));
    }

    /// An answer of the tab sessions dialog `dialog`; a deleted session can be brought back from the dialog until it
    /// closes.
    fn session_answer(&mut self, dialog: &WeakEntity<TabSessions>, action: &SessionAction, wcx: &mut WinCx<'_, '_>) {
        if let SessionAction::Open(id, OpenMode::Replace) = action
            && let Some(question) = self.replace_question()
        {
            let _ = dialog.update(wcx.cx, |d, cx| {
                d.ask_replace(*id, question);
                cx.notify();
            });
            return;
        }
        let deleted = match action {
            SessionAction::Delete(id) => SessionStore::read(wcx.cx).tab_session(*id).cloned(),
            _ => None,
        };
        if self.session_action(action.clone(), wcx) {
            wcx.request(WindowRequest::CloseDialog);
        } else if let Some(deleted) = deleted {
            let _ = dialog.update(wcx.cx, |d, cx| {
                d.set_deleted(Some(deleted));
                cx.notify();
            });
        }
        wcx.request(WindowRequest::Notify);
    }

    /// Carries out `action`; returns true when the dialog should close.
    fn session_action(&mut self, action: SessionAction, wcx: &mut WinCx<'_, '_>) -> bool {
        let mut close = false;
        match action {
            SessionAction::Close => return true,
            SessionAction::Save(name) => {
                let saved = self.saved_tabs(name, wcx.cx);
                SessionStore::change(wcx.cx, |s| s.save_tab_session(saved));
            }
            SessionAction::Update(id) => {
                let name = SessionStore::read(wcx.cx).tab_session(id).map(|s| s.name.clone());
                let Some(name) = name else { return false };
                let saved = SavedTabSession { id, ..self.saved_tabs(name, wcx.cx) };
                SessionStore::change(wcx.cx, |s| {
                    if let Some(session) = s.tab_session_mut(id) {
                        *session = saved;
                    }
                });
            }
            SessionAction::Rename(id, name) => SessionStore::change(wcx.cx, |s| {
                if let Some(session) = s.tab_session_mut(id) {
                    session.name = name;
                }
            }),
            SessionAction::Delete(id) => SessionStore::change(wcx.cx, |s| {
                s.remove_tab_session(id);
            }),
            SessionAction::Restore(session) => SessionStore::change(wcx.cx, |s| s.save_tab_session(session)),
            SessionAction::Open(id, mode) => {
                let saved = SessionStore::read(wcx.cx).tab_session(id).cloned();
                let Some(saved) = saved else { return false };
                let (tabs, groups, active) = saved.instantiate();
                // A saved session's shells start anew: it has no parked ones.
                let bundle = TabBundle { tabs, groups, active, ..Default::default() };
                match mode {
                    OpenMode::NewWindow => {
                        let id = wcx.read.id().to_owned();
                        wcx.cx.defer(move |cx| window_list::process(cx).open_bundle(bundle, Some(&id), None, cx));
                    }
                    OpenMode::Add => {
                        let end = self.tabs.strip().tabs().len();
                        let ids = self.tabs.insert_bundle(bundle, end);
                        self.shells().restore_terminals(TabScope::Only(&ids), wcx);
                    }
                    OpenMode::Replace | OpenMode::ReplaceConfirmed => {
                        let old: Vec<TabId> = self.tabs.strip().tabs().iter().map(|t| t.id()).collect();
                        let end = self.tabs.strip().tabs().len();
                        // The window's groups go with its tabs (groups without tabs too).
                        let keep: Vec<GroupId> = bundle.groups.iter().map(|g| g.id).collect();
                        let ids = self.tabs.insert_bundle(bundle, end);
                        self.shells().restore_terminals(TabScope::Only(&ids), wcx);
                        self.tabs.close_many(&old);
                        self.tabs.grouping().keep_groups(&keep);
                    }
                }
                self.activate(self.tabs.strip().active(), wcx);
                close = true;
            }
        }
        SessionStore::save(wcx.cx);
        close
    }

    /// What "Replace tabs" would close beyond plain tabs – pinned tabs and running shells – as the question to ask
    /// first; `None` when nothing of that kind is open.
    fn replace_question(&self) -> Option<String> {
        let pinned = self.tabs.strip().tabs().iter().filter(|t| t.pinned()).count();
        let shells: usize = self.tabs.strip().tabs().iter().map(|t| t.terms().sessions().len()).sum();
        match (pinned, shells) {
            (0, 0) => None,
            (p, 0) => Some(filemar_i18n::tf!("sessions.replacing_also_closes_pinned", p)),
            (0, s) => Some(filemar_i18n::tf!("sessions.replacing_also_ends_running", s)),
            (p, s) => Some(filemar_i18n::tf!("sessions.replacing_closes_pinned_ends_shells", p, s)),
        }
    }

    /// The window's tabs as a saved session named `name`.
    fn saved_tabs(&self, name: String, cx: &gpui::App) -> SavedTabSession {
        let bundle = super::workspace::live_bundle(&self.tabs, cx);
        let saved = Some(Timestamp::now());
        SavedTabSession {
            id: TabSessionId::new(),
            name,
            tabs: bundle.tabs,
            groups: bundle.groups,
            active_tab: bundle.active,
            saved,
        }
    }
}
