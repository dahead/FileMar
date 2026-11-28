//! The terminals of one tab: beside or below the file list (resizable, hideable), or the whole tab (shell tab).
//! A tab owns one [`TabTerminals`] (`Tab::terms`); the sessions are entities, so moving a shell to another tab of
//! the window just moves its handle.

use super::TermSession;
use filemar_core::session::{TabState, TerminalState};
use gpui::{App, Bounds, Entity, Pixels};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) struct TabTerminals {
    pub(crate) sessions: Vec<Entity<TermSession>>,
    pub(crate) active: usize,
    /// Below the file list (else beside it).
    pub(crate) below: bool,
    /// Share of the tab's area the terminals take.
    pub(crate) ratio: f32,
    /// Hidden (the shells keep running).
    pub(crate) hidden: bool,
    /// The tab shows terminals only.
    pub(crate) shell_tab: bool,
    /// The divider is being dragged: (ratio at the start, pointer position along the split axis at the start).
    pub(crate) drag: Option<(f32, f32)>,
    /// The tab's area at the last draw (the divider drag measures against it).
    pub(crate) bounds: Rc<Cell<Bounds<Pixels>>>,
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
            drag: None,
            bounds: Rc::default(),
        }
    }
}

impl TabTerminals {
    /// Terminals are on screen.
    pub(crate) fn visible(&self) -> bool {
        !self.sessions.is_empty() && (self.shell_tab || !self.hidden)
    }

    pub(crate) fn active_session(&self) -> Option<&Entity<TermSession>> {
        self.sessions.get(self.active)
    }

    /// Adds `session` and shows it.
    pub(crate) fn add(&mut self, session: Entity<TermSession>) {
        self.sessions.push(session);
        self.active = self.sessions.len() - 1;
        self.hidden = false;
    }

    /// Removes session `index` (its shell ends when the last handle is dropped).
    pub(crate) fn remove(&mut self, index: usize) -> Option<Entity<TermSession>> {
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
    pub(crate) fn remove_exited(&mut self, cx: &App) -> bool {
        let before = self.sessions.len();
        let active_id = self.active_session().map(|s| s.entity_id());
        self.sessions.retain(|s| !s.read(cx).exited());
        let pos = active_id.and_then(|id| self.sessions.iter().position(|s| s.entity_id() == id));
        self.active = pos.unwrap_or(self.active).min(self.sessions.len().saturating_sub(1));
        self.sessions.len() != before
    }

    /// Writes the terminals into `state`.
    pub(crate) fn save(&self, state: &mut TabState, cx: &App) {
        state.shell_tab = self.shell_tab;
        state.active_terminal = self.active;
        state.terminals_below = self.below;
        state.terminal_ratio = self.ratio;
        state.terminals_hidden = self.hidden;
        state.terminals = self
            .sessions
            .iter()
            .map(|s| {
                let s = s.read(cx);
                TerminalState {
                    shell: s.shell_id().to_owned(),
                    directory: s.folder().to_string_lossy().into_owned(),
                    live: 0,
                }
            })
            .collect();
    }

    /// Like [`Self::save`], but the running shells leave the tab and are parked, so the window receiving the tab
    /// takes them over ([`Self::restore`]).
    pub(crate) fn park(&mut self, state: &mut TabState, cx: &mut App) {
        self.save(state, cx);
        for (session, saved) in self.sessions.drain(..).zip(&mut state.terminals) {
            saved.live = super::park(session, cx);
        }
    }

    /// Terminals from a saved tab: parked shells are taken over, the others start when first shown.
    pub(crate) fn restore(state: &TabState, cx: &mut App) -> TabTerminals {
        let sessions: Vec<Entity<TermSession>> = state
            .terminals
            .iter()
            .map(|t| {
                let live = (t.live != 0).then(|| super::unpark(t.live, cx)).flatten();
                // The folder its shell was in, as the shell reported it; read from the session file, which may be
                // edited by hand, so checked: a path that is not on this computer starts the shell at home.
                let dir =
                    crate::archive::local_path(std::path::Path::new(&t.directory)).unwrap_or_else(super::home_folder);
                live.unwrap_or_else(|| TermSession::create(&t.shell, dir, cx))
            })
            .collect();
        TabTerminals {
            active: state.active_terminal.min(sessions.len().saturating_sub(1)),
            shell_tab: state.shell_tab && !sessions.is_empty(),
            sessions,
            below: state.terminals_below,
            ratio: state.terminal_ratio.clamp(0.1, 0.9),
            hidden: state.terminals_hidden,
            drag: None,
            bounds: Rc::default(),
        }
    }
}
