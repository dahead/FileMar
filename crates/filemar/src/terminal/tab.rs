//! The terminals of one tab: beside or below the file list (resizable, hideable), or the whole tab (shell tab).

use super::TermSession;
use filemar_core::session::{TabState, TerminalState};
use std::path::PathBuf;

pub struct TabTerminals {
    pub sessions: Vec<TermSession>,
    pub active: usize,
    /// Below the file list (else beside it).
    pub below: bool,
    /// Share of the tab's area the terminals take.
    pub ratio: f32,
    /// Hidden (the shells keep running).
    pub hidden: bool,
    /// The tab shows terminals only.
    pub shell_tab: bool,
}

impl Default for TabTerminals {
    fn default() -> Self {
        let d = TabState::default();
        TabTerminals {
            sessions: Vec::new(),
            active: 0,
            below: d.terminals_below,
            ratio: d.terminal_ratio,
            hidden: false,
            shell_tab: false,
        }
    }
}

impl TabTerminals {
    /// Terminals are on screen.
    pub fn visible(&self) -> bool {
        !self.sessions.is_empty() && (self.shell_tab || !self.hidden)
    }

    pub fn active_session(&self) -> Option<&TermSession> {
        self.sessions.get(self.active)
    }

    pub fn active_session_mut(&mut self) -> Option<&mut TermSession> {
        self.sessions.get_mut(self.active)
    }

    /// Adds `session` and shows it.
    pub fn add(&mut self, session: TermSession) {
        self.sessions.push(session);
        self.active = self.sessions.len() - 1;
        self.hidden = false;
    }

    /// Removes session `index` (its shell ends when it is dropped).
    pub fn remove(&mut self, index: usize) -> Option<TermSession> {
        if index >= self.sessions.len() {
            return None;
        }
        let session = self.sessions.remove(index);
        if self.active > index || self.active >= self.sessions.len() {
            self.active = self.active.saturating_sub(1);
        }
        Some(session)
    }

    /// Drops sessions whose shell exited; true if any did.
    pub fn remove_exited(&mut self) -> bool {
        let before = self.sessions.len();
        let active_id = self.active_session().map(|s| s.id);
        self.sessions.retain(|s| !s.exited());
        let pos = active_id.and_then(|id| self.sessions.iter().position(|s| s.id == id));
        self.active = pos.unwrap_or(self.active).min(self.sessions.len().saturating_sub(1));
        self.sessions.len() != before
    }

    /// Writes the terminals into `state`.
    pub fn save(&self, state: &mut TabState) {
        state.shell_tab = self.shell_tab;
        state.active_terminal = self.active;
        state.terminals_below = self.below;
        state.terminal_ratio = self.ratio;
        state.terminals_hidden = self.hidden;
        state.terminals = self
            .sessions
            .iter()
            .map(|s| TerminalState {
                shell: s.shell_id().to_owned(),
                directory: s.folder().to_string_lossy().into_owned(),
                live: 0,
            })
            .collect();
    }

    /// Like [`Self::save`], but the running shells leave the tab and are parked, so the window receiving the tab
    /// takes them over ([`Self::restore`]).
    pub fn park(&mut self, state: &mut TabState) {
        self.save(state);
        for (session, saved) in self.sessions.drain(..).zip(&mut state.terminals) {
            saved.live = super::park(session);
        }
    }

    /// Terminals from a saved tab: parked shells are taken over, the others start when first shown.
    pub fn restore(state: &TabState) -> TabTerminals {
        let sessions: Vec<TermSession> = state
            .terminals
            .iter()
            .map(|t| {
                let live = (t.live != 0).then(|| super::unpark(t.live)).flatten();
                live.unwrap_or_else(|| TermSession::new(&t.shell, PathBuf::from(&t.directory)))
            })
            .collect();
        TabTerminals {
            active: state.active_terminal.min(sessions.len().saturating_sub(1)),
            shell_tab: state.shell_tab && !sessions.is_empty(),
            sessions,
            below: state.terminals_below,
            ratio: state.terminal_ratio.clamp(0.1, 0.9),
            hidden: state.terminals_hidden,
        }
    }
}
