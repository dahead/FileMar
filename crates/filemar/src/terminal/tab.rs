//! The terminals of one tab: beside or below the file list (resizable, hideable), or the whole tab (shell tab).
//! A tab owns one [`TabTerminals`] (`Tab::terms`); the sessions are entities, so moving a shell to another tab of
//! the window just moves its handle.

use super::parked;
use super::session::{TermSession, TermSessionId};
use super::shell::home_folder;
use filemar_core::session::{PaneShare, TabContent, TerminalDock, TerminalPane, TerminalState};
use filemar_core::settings::TerminalPlacement;
use filemar_ui_base::theme::metrics as m;
use gpui::{App, Bounds, Entity, Pixels, Point};
use std::cell::Cell;
use std::rc::Rc;

/// A shell's place among its tab's shells, in the order of their pills. It holds until a shell is added or removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ShellIx(usize);

pub(crate) struct TabTerminals {
    sessions: Vec<Entity<TermSession>>,
    active: usize,
    layout: TerminalLayout,
    /// The divider between list and terminals is being dragged.
    dragging: bool,
    /// The tab's area at the last draw (the divider drag measures against it).
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

/// How a tab shows its terminals.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TerminalLayout {
    /// The terminals are the whole tab; `dock` is kept for when it shows its folder again.
    ShellTab { dock: TerminalDock },
    /// Beside or below the file list.
    Docked(TerminalDock),
}

impl TerminalLayout {
    pub(crate) fn dock(&self) -> &TerminalDock {
        match self {
            TerminalLayout::ShellTab { dock } | TerminalLayout::Docked(dock) => dock,
        }
    }

    fn dock_mut(&mut self) -> &mut TerminalDock {
        match self {
            TerminalLayout::ShellTab { dock } | TerminalLayout::Docked(dock) => dock,
        }
    }
}

impl Default for TabTerminals {
    fn default() -> Self {
        TabTerminals {
            sessions: Vec::new(),
            active: 0,
            layout: TerminalLayout::Docked(TerminalDock::default()),
            dragging: false,
            bounds: Rc::default(),
        }
    }
}

impl TabTerminals {
    /// Terminals are on screen.
    pub(crate) fn visible(&self) -> bool {
        !self.sessions.is_empty()
            && match self.layout {
                TerminalLayout::ShellTab { .. } => true,
                TerminalLayout::Docked(dock) => !dock.hidden,
            }
    }

    /// The strip of terminal tabs is shown: always beside the list, in a shell tab only for more than one shell.
    pub(crate) fn shows_strip(&self) -> bool {
        !(self.shell_tab() && self.sessions.len() < 2)
    }

    pub(crate) fn layout(&self) -> TerminalLayout {
        self.layout
    }

    pub(crate) fn sessions(&self) -> &[Entity<TermSession>] {
        &self.sessions
    }

    /// The sessions with their places.
    pub(crate) fn sessions_ix(&self) -> impl Iterator<Item = (ShellIx, &Entity<TermSession>)> {
        self.sessions.iter().enumerate().map(|(i, s)| (ShellIx(i), s))
    }

    /// The shown session's place.
    pub(crate) fn active(&self) -> ShellIx {
        ShellIx(self.active)
    }

    pub(crate) fn session(&self, ix: ShellIx) -> Option<&Entity<TermSession>> {
        self.sessions.get(ix.0)
    }

    pub(crate) fn active_session(&self) -> Option<&Entity<TermSession>> {
        self.sessions.get(self.active)
    }

    /// Makes session `ix` the shown one (the last one for a place past the end).
    pub(crate) fn activate(&mut self, ix: ShellIx) {
        self.active = ix.0.min(self.sessions.len().saturating_sub(1));
    }

    pub(crate) fn placement(&self) -> TerminalPlacement {
        self.layout.dock().placement
    }

    pub(crate) fn set_placement(&mut self, placement: TerminalPlacement) {
        self.layout.dock_mut().placement = placement;
    }

    /// Hides or shows the docked pane (a shell tab shows its terminals anyway).
    pub(crate) fn set_hidden(&mut self, hidden: bool) {
        self.layout.dock_mut().hidden = hidden;
    }

    /// The tab shows terminals only.
    pub(crate) fn shell_tab(&self) -> bool {
        matches!(self.layout, TerminalLayout::ShellTab { .. })
    }

    /// The terminals become the whole tab, or go back beside its file list.
    pub(crate) fn set_shell_tab(&mut self, shell_tab: bool) {
        let dock = *self.layout.dock();
        self.layout = if shell_tab { TerminalLayout::ShellTab { dock } } else { TerminalLayout::Docked(dock) };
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
        let dock = self.layout.dock_mut();
        let (avail, size) = match dock.placement {
            TerminalPlacement::Below => (f32::from(b.size.height), f32::from(b.bottom() - at.y)),
            TerminalPlacement::Beside => (f32::from(b.size.width), f32::from(b.right() - at.x)),
        };
        let min = m::TERMINAL_MIN_SIZE.min(avail / 2.0);
        let share = PaneShare::new(size.clamp(min, (avail - min).max(min)) / avail.max(1.0));
        if (share.get() - dock.share.get()).abs() > f32::EPSILON {
            dock.share = share;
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
        self.set_hidden(false);
    }

    /// The place of the session with id `id`, if it is one of this tab's.
    pub(crate) fn position_of(&self, id: TermSessionId, cx: &App) -> Option<ShellIx> {
        self.sessions.iter().position(|s| s.read(cx).id() == id).map(ShellIx)
    }

    /// Moves session `from` to place `to` (the others close up behind it); the shown session stays shown. True if
    /// the order changed.
    pub(crate) fn move_shell(&mut self, from: ShellIx, to: ShellIx) -> bool {
        let shown = self.sessions.get(self.active).map(Entity::entity_id);
        if !filemar_core::navigation::move_entry(&mut self.sessions, from.0, to.0) {
            return false;
        }
        self.active = shown.and_then(|id| self.sessions.iter().position(|s| s.entity_id() == id)).unwrap_or(0);
        true
    }

    /// Removes session `ix` (its shell ends when the last handle is dropped).
    pub(crate) fn remove(&mut self, ix: ShellIx) -> Option<Entity<TermSession>> {
        let index = ix.0;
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
        match (self.shell_tab(), kept) {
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
        TerminalPane { terminals, active: self.active, dock: *self.layout.dock() }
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
        let dock = pane.dock;
        let layout = if shells_only && !sessions.is_empty() {
            TerminalLayout::ShellTab { dock }
        } else {
            TerminalLayout::Docked(dock)
        };
        TabTerminals {
            active: pane.active.min(sessions.len().saturating_sub(1)),
            sessions,
            layout,
            dragging: false,
            bounds: Rc::default(),
        }
    }
}
