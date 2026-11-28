//! Embedded shells. A [`TermSession`] (a GPUI entity) is one shell with its emulator
//! ([`filemar_term::Term`]) and the threads that connect them ([`io`]); [`view`] paints it, [`input`]
//! turns keys, mouse and clipboard into input, [`ime`] takes typed and composed text, [`area`] is the terminal area
//! of a tab (session strip and view), [`tab`] the terminals a tab owns.
//!
//! A session starts its shell only when it is first shown (restored sessions cost nothing until then). Sessions
//! moving to another window are parked between the windows ([`park`], [`unpark`]) so the shells keep running.
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M6")]

pub(crate) mod area;
mod colors;
mod ime;
pub(crate) mod input;
mod io;
pub(crate) mod tab;
pub(crate) mod view;

use filemar_core::launch::{self, ShellFamily, ShellInfo};
use filemar_fs::path::LocalPath;
use filemar_platform::pty::PtySize;
use filemar_term::{DEFAULT_SCROLLBACK, Modes, Term};
use gpui::{
    App, AppContext as _, Context, CursorStyle, Entity, EventEmitter, FocusHandle, Global, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Render, Styled as _, Task, Window, div,
};
use io::{Ctl, IoShared};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Called by the I/O threads when there is new output (or the shell ended).
pub(crate) type Wake = Arc<dyn Fn() + Send + Sync>;

/// The system's home folder, where a shell starts that has no folder on this computer; empty when none is known
/// (the shell cannot start then and says so).
pub(crate) fn home_folder() -> LocalPath {
    std::env::home_dir().map(LocalPath::from_system).unwrap_or_default()
}

/// A new emulator that takes a folder reported by the shell only from this computer (not from a server it went to).
fn new_term() -> Term {
    let mut term = Term::new(80, 24, DEFAULT_SCROLLBACK);
    term.set_local_hosts(filemar_platform::current().system().host_names());
    term
}

/// What a session tells the window: its title changed or its shell ended (the strip and tabs follow).
pub(crate) enum TermEvent {
    Changed,
}

pub(crate) struct TermSession {
    pub(crate) id: u64,
    /// Shell id from the settings or the session; resolved against the detected shells when starting.
    shell_id: String,
    shell: Option<ShellInfo>,
    /// Folder the shell started in.
    pub(crate) dir: LocalPath,
    term: Arc<Mutex<Term>>,
    shared: Arc<IoShared>,
    tx: Option<Sender<Ctl>>,
    pub(crate) view: view::ViewState,
    pub(crate) focus: FocusHandle,
    wake: Wake,
    /// Title and exit state last reported to the window.
    reported: (String, bool),
    /// Text being composed by an input method (shown at the cursor).
    pub(crate) marked: Option<String>,
    _pump: Task<()>,
}

impl EventEmitter<TermEvent> for TermSession {}

impl TermSession {
    pub(crate) fn new(shell_id: &str, dir: LocalPath, cx: &mut Context<Self>) -> TermSession {
        use futures::StreamExt as _;
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        let wake: Wake = Arc::new(move || {
            let _ = tx.unbounded_send(());
        });
        // Output wakes this task; wake-ups that piled up while a frame was drawn are merged into one redraw.
        let pump = cx.spawn(async move |this, cx| {
            while rx.next().await.is_some() {
                while rx.try_recv().is_ok() {}
                if this.update(cx, |s, cx| s.output_arrived(cx)).is_err() {
                    break;
                }
            }
        });
        TermSession {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            shell_id: shell_id.to_owned(),
            shell: None,
            dir,
            term: Arc::new(Mutex::new(new_term())),
            shared: IoShared::new(wake.clone()),
            tx: None,
            view: Default::default(),
            focus: cx.focus_handle(),
            wake,
            reported: (String::new(), false),
            marked: None,
            _pump: pump,
        }
    }

    /// A new session entity for `shell_id` (empty: the default shell) in `dir`.
    pub(crate) fn create(shell_id: &str, dir: LocalPath, cx: &mut App) -> Entity<TermSession> {
        cx.new(|cx| TermSession::new(shell_id, dir, cx))
    }

    fn output_arrived(&mut self, cx: &mut Context<Self>) {
        let now = (self.title(), self.exited());
        if now != self.reported {
            self.reported = now;
            cx.emit(TermEvent::Changed);
        }
        cx.notify();
    }

    pub(crate) fn started(&self) -> bool {
        self.tx.is_some() || self.shared.failed.load(Ordering::Acquire)
    }

    /// Starts the shell once the shells are known and the view has its size (called when the view is laid out).
    pub(crate) fn ensure_started(&mut self, shells: Option<&[ShellInfo]>, size: PtySize) {
        if self.started() {
            return;
        }
        let Some(shells) = shells else { return };
        let Some(info) = launch::find_shell(shells, &self.shell_id).cloned() else {
            io::fail(&self.term, &self.shared, filemar_i18n::t("terminal.no_shell_found"));
            return;
        };
        self.shell_id = info.id.clone();
        io::lock(&self.term).resize(size.cols as usize, size.rows as usize);
        let tx = io::start(info.clone(), self.dir.clone(), size, self.term.clone(), self.shared.clone());
        self.shell = Some(info);
        self.tx = Some(tx);
    }

    /// The session's shell process ended by itself (not a failed start): the session can go.
    pub(crate) fn exited(&self) -> bool {
        self.shared.exited.load(Ordering::Acquire) && !self.shared.failed.load(Ordering::Acquire)
    }

    pub(crate) fn write(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(Ctl::Write(bytes));
        }
    }

    pub(crate) fn resize(&mut self, size: PtySize) {
        io::lock(&self.term).resize(size.cols as usize, size.rows as usize);
        if let Some(tx) = &self.tx {
            let _ = tx.send(Ctl::Resize(size));
        }
    }

    pub(crate) fn term(&self) -> std::sync::MutexGuard<'_, Term> {
        io::lock(&self.term)
    }

    pub(crate) fn modes(&self) -> Modes {
        *self.term().modes()
    }

    /// Title for tabs and the session strip: the program's title, else the shell's name.
    pub(crate) fn title(&self) -> String {
        let t = self.term();
        match t.title() {
            "" => self.shell_name().to_owned(),
            title => title.to_owned(),
        }
    }

    pub(crate) fn shell_name(&self) -> &str {
        self.shell.as_ref().map_or(self.shell_id.as_str(), |s| s.name.as_str())
    }

    pub(crate) fn shell_id(&self) -> &str {
        &self.shell_id
    }

    /// The folder the shell is in, as far as known (reported by the shell, else where it started).
    pub(crate) fn folder(&self) -> LocalPath {
        // The shell reports its own folder.
        self.term().cwd().map_or_else(|| self.dir.clone(), LocalPath::from_system)
    }

    /// Changes the shell's folder (a shell tab navigated by the user). Skipped while a program runs in the shell (the
    /// writer thread asks the platform; a full-screen program is known here) and for a path that cannot be typed
    /// safely ([`launch::cd_command`], which also empties the input line first).
    pub(crate) fn follow(&mut self, path: &LocalPath) {
        let family = self.shell.as_ref().map_or(ShellFamily::Other, |s| s.family);
        if self.tx.is_none() || self.modes().alt_screen {
            self.dir = path.clone();
            return;
        }
        if let (Some(cmd), Some(tx)) = (launch::cd_command(family, path), &self.tx) {
            let _ = tx.send(Ctl::Command(cmd.into_bytes()));
        }
    }

    /// Ends the shell and starts a new one of the same kind in its folder (when it is shown next).
    pub(crate) fn restart(&mut self, cx: &mut Context<Self>) {
        self.kill();
        self.dir = self.folder();
        self.shell = None;
        self.term = Arc::new(Mutex::new(new_term()));
        self.shared = IoShared::new(self.wake.clone());
        self.view = Default::default();
        self.marked = None;
        cx.notify();
    }

    /// Empties the history (Clear scrollback).
    pub(crate) fn clear_history(&mut self, cx: &mut Context<Self>) {
        self.view.scroll = 0;
        self.view.selection = None;
        self.term().clear_history();
        cx.notify();
    }

    fn kill(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Ctl::Kill);
        }
    }
}

impl Render for TermSession {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(crate::shared::Shared::get(cx).settings().theme, window);
        let focused = self.focus.is_focused(window);
        let tracker = self.drag_tracker(cx);
        div()
            .id(("terminal", self.id))
            .size_full()
            .track_focus(&self.focus)
            .key_context("Terminal")
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_scroll_wheel(cx.listener(Self::scroll_wheel))
            .child(view::TerminalElement { session: cx.entity(), palette: p, focused })
            .children(tracker)
    }
}

impl Drop for TermSession {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Sessions between two windows (a tab is being moved).
#[derive(Default)]
struct Parked(Vec<Entity<TermSession>>);

impl Global for Parked {}

/// Keeps `session` running while its tab moves to another window; returns the key to pick it up with.
pub(crate) fn park(session: Entity<TermSession>, cx: &mut App) -> u64 {
    let id = session.read(cx).id;
    cx.default_global::<Parked>().0.push(session);
    id
}

/// Ends the parked shells of `tabs`, which leave for another process: it cannot take a running shell over and
/// starts its own (a parked id does not survive serialization), so these would run on unseen until exit.
pub(crate) fn end_parked(tabs: &[filemar_core::session::TabState], cx: &mut App) {
    for live in tabs.iter().flat_map(|t| &t.terminals).map(|t| t.live).filter(|&l| l != 0) {
        drop(unpark(live, cx));
    }
}

/// Takes a parked session back (in the window that received its tab).
pub(crate) fn unpark(id: u64, cx: &mut App) -> Option<Entity<TermSession>> {
    let i = cx.try_global::<Parked>()?.0.iter().position(|s| s.read(cx).id == id)?;
    Some(cx.global_mut::<Parked>().0.swap_remove(i))
}
