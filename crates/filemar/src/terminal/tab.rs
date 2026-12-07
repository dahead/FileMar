//! The terminals of one tab: beside or below the file list (resizable, hideable), or the whole tab (shell tab).
//! A tab owns one [`TabTerminals`] (`Tab::terms`); the sessions are entities, so moving a shell to another tab of
//! the window just moves its handle.

use super::parked;
use super::session::{TermSession, TermSessionId};
use super::shell::home_folder;
use filemar_core::session::{TabContent, TerminalPane, TerminalState};
use filemar_core::settings::TerminalPlacement;
use filemar_ui_base::theme::metrics as m;
use gpui::{App, Bounds, Entity, Pixels, Point};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) struct TabTerminals {
    sessions: Vec<Entity<TermSession>>,
    active: usize,
    placement: TerminalPlacement,
    /// Share of the tab's area the terminals take.
    ratio: f32,
    /// Hidden (the shells keep running).
    hidden: bool,
    /// The tab shows terminals only.
    shell_tab: bool,
    /// The divider between list and terminals is being dragged.
    dragging: bool,
    /// The tab's area at the last draw (the divider drag measures against it).
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Default for TabTerminals {
    fn default() -> Self {
        let d = TerminalPane::default();
        TabTerminals {
            sessions: Vec::new(),
            active: 0,
            placement: d.placement,
            ratio: d.ratio,
            hidden: false,
            shell_tab: false,
            dragging: false,
            bounds: Rc::default(),
        }
    }
}

impl TabTerminals {
    /// Terminals are on screen.
    pub(crate) fn visible(&self) -> bool {
        !self.sessions.is_empty() && (self.shell_tab || !self.hidden)
    }

    pub(crate) fn sessions(&self) -> &[Entity<TermSession>] {
        &self.sessions
    }

    pub(crate) fn active(&self) -> usize {
        self.active
    }

    pub(crate) fn active_session(&self) -> Option<&Entity<TermSession>> {
        self.sessions.get(self.active)
    }

    /// Makes session `index` the shown one (the last one for an index past the end).
    pub(crate) fn activate(&mut self, index: usize) {
        self.active = index.min(self.sessions.len().saturating_sub(1));
    }

    pub(crate) fn placement(&self) -> TerminalPlacement {
        self.placement
    }

    pub(crate) fn set_placement(&mut self, placement: TerminalPlacement) {
        self.placement = placement;
    }

    pub(crate) fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    pub(crate) fn shell_tab(&self) -> bool {
        self.shell_tab
    }

    pub(crate) fn set_shell_tab(&mut self, shell_tab: bool) {
        self.shell_tab = shell_tab;
    }

    pub(crate) fn ratio(&self) -> f32 {
        self.ratio
    }

    /// The tab's area as drawn last: the canvas that fills it writes it here.
    pub(crate) fn bounds_cell(&self) -> Rc<Cell<Bounds<Pixels>>> {
        self.bounds.clone()
    }

    pub(crate) fn dragging(&self) -> bool {
        self.dragging
    }

    /// The divider was pressed.
    pub(crate) fn start_drag(&mut self) {
        self.dragging = true;
    }

    /// The divider follows the pointer at `at` (both parts keep their minimum size); true if the ratio changed.
    pub(crate) fn drag_to(&mut self, at: Point<Pixels>) -> bool {
        if !self.dragging {
            return false;
        }
        let b = self.bounds.get();
        let (avail, size) = match self.placement {
            TerminalPlacement::Below => (f32::from(b.size.height), f32::from(b.bottom() - at.y)),
            TerminalPlacement::Beside => (f32::from(b.size.width), f32::from(b.right() - at.x)),
        };
        let min = m::TERMINAL_MIN_SIZE.min(avail / 2.0);
        let ratio = (size.clamp(min, (avail - min).max(min)) / avail.max(1.0)).clamp(0.05, 0.95);
        if (ratio - self.ratio).abs() > f32::EPSILON {
            self.ratio = ratio;
            return true;
        }
        false
    }

    pub(crate) fn end_drag(&mut self) {
        self.dragging = false;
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
        self.sessions.retain(|s| !s.read(cx).shell().exited());
        let pos = active_id.and_then(|id| self.sessions.iter().position(|s| s.entity_id() == id));
        self.active = pos.unwrap_or(self.active).min(self.sessions.len().saturating_sub(1));
        self.sessions.len() != before
    }

    /// What a tab whose session record shows `kept` shows now: its shells only while it is a shell tab, else its
    /// folder (with the record's `recursive` flag).
    pub(crate) fn shows(&self, kept: TabContent) -> TabContent {
        match (self.shell_tab, kept) {
            (true, _) => TabContent::ShellsOnly,
            (false, TabContent::ShellsOnly) => TabContent::default(),
            (false, folder) => folder,
        }
    }

    /// The pane as the session keeps it.
    pub(crate) fn pane(&self, cx: &App) -> TerminalPane {
        let terminals = (self.sessions.iter())
            .map(|s| {
                let shell = s.read(cx).shell();
                TerminalState { shell: shell.id().cloned(), directory: shell.folder() }
            })
            .collect();
        TerminalPane {
            terminals,
            active: self.active,
            placement: self.placement,
            ratio: self.ratio,
            hidden: self.hidden,
        }
    }

    /// The running shells leave the tab and are parked, so the window receiving the tab takes them over
    /// ([`Self::restore`]); returns their ids, one per terminal of the tab's [`Self::pane`] taken before.
    pub(crate) fn park(&mut self, cx: &mut App) -> Vec<TermSessionId> {
        self.sessions.drain(..).map(|session| parked::park(session, cx)).collect()
    }

    /// Terminals from a saved pane: the shells parked for it (`parked`, the first terminals of `pane`, one id each)
    /// are taken over, the others start when first shown; `shells_only`: the tab showed only them.
    pub(crate) fn restore(pane: &TerminalPane, shells_only: bool, parked: &[TermSessionId], cx: &mut App) -> Self {
        let sessions: Vec<Entity<TermSession>> = (pane.terminals.iter())
            .enumerate()
            .map(|(i, t)| {
                let live = parked.get(i).and_then(|&id| parked::unpark(id, cx));
                // The folder its shell was in, as the shell reported it; read from the session file, which may be
                // edited by hand, so checked: a path that is not on this computer starts the shell at home.
                let dir = t.directory.as_deref().and_then(crate::archive::local_path).or_else(home_folder);
                live.unwrap_or_else(|| TermSession::create(t.shell.clone(), dir, cx))
            })
            .collect();
        TabTerminals {
            active: pane.active.min(sessions.len().saturating_sub(1)),
            shell_tab: shells_only && !sessions.is_empty(),
            sessions,
            placement: pane.placement,
            ratio: pane.ratio.clamp(0.1, 0.9),
            hidden: pane.hidden,
            dragging: false,
            bounds: Rc::default(),
        }
    }
}
