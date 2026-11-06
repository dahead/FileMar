//! Embedded shells. A [`TermSession`] is one shell with its emulator ([`filemar_core::terminal::Term`]) and the
//! threads that connect them ([`io`]); [`view`] draws it, [`input`] turns keys, mouse and clipboard into input,
//! [`area`] is the terminal area of a tab (session strip and view), [`tab`] the terminals a tab owns.
//!
//! A session starts its shell only when it is first shown (restored sessions cost nothing until then). Sessions
//! moving to another window are parked here between the windows ([`park`], [`unpark`]) so the shells keep running.

pub mod area;
mod colors;
pub mod input;
mod io;
pub mod tab;
pub mod view;

use filemar_core::terminal::shell::{self, ShellFamily, ShellInfo};
use filemar_core::terminal::{DEFAULT_SCROLLBACK, Modes, Term};
use filemar_platform::Platform;
use filemar_platform::pty::PtySize;
use io::{Ctl, IoShared};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub struct TermSession {
    pub id: u64,
    /// Shell id from the settings or the session; resolved against the detected shells when starting.
    shell_id: String,
    shell: Option<ShellInfo>,
    /// Folder the shell started in.
    pub dir: PathBuf,
    term: Arc<Mutex<Term>>,
    shared: Arc<IoShared>,
    tx: Option<Sender<Ctl>>,
    pub view: view::ViewState,
}

impl TermSession {
    pub fn new(shell_id: &str, dir: PathBuf) -> TermSession {
        TermSession {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            shell_id: shell_id.to_owned(),
            shell: None,
            dir,
            term: Arc::new(Mutex::new(Term::new(80, 24, DEFAULT_SCROLLBACK))),
            shared: IoShared::new(),
            tx: None,
            view: Default::default(),
        }
    }

    /// Widget id of the session's view (keyboard focus).
    pub fn widget_id(&self) -> egui::Id {
        egui::Id::unique(("terminal", self.id))
    }

    pub fn started(&self) -> bool {
        self.tx.is_some() || self.shared.failed.load(Ordering::Acquire)
    }

    /// Starts the shell once the shells are known and the view has its size. Called every frame the session is
    /// shown; repaints go to `ctx`.
    pub fn ensure_started(
        &mut self,
        ctx: &egui::Context,
        platform: &'static dyn Platform,
        shells: Option<&[ShellInfo]>,
        size: PtySize,
    ) {
        self.rebind(ctx);
        if self.started() {
            return;
        }
        let Some(shells) = shells else { return };
        let Some(info) = shell::find(shells, &self.shell_id).cloned() else {
            io::fail(&self.term, &self.shared, filemar_core::i18n::t("No shell found."));
            return;
        };
        self.shell_id = info.id.clone();
        io::lock(&self.term).resize(size.cols as usize, size.rows as usize);
        let tx = io::start(platform, info.clone(), self.dir.clone(), size, self.term.clone(), self.shared.clone());
        self.shell = Some(info);
        self.tx = Some(tx);
    }

    /// The session's shell process ended by itself (not a failed start): the session can go.
    pub fn exited(&self) -> bool {
        self.shared.exited.load(Ordering::Acquire) && !self.shared.failed.load(Ordering::Acquire)
    }

    pub fn write(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(Ctl::Write(bytes));
        }
    }

    pub fn resize(&mut self, size: PtySize) {
        io::lock(&self.term).resize(size.cols as usize, size.rows as usize);
        if let Some(tx) = &self.tx {
            let _ = tx.send(Ctl::Resize(size));
        }
    }

    pub fn term(&self) -> std::sync::MutexGuard<'_, Term> {
        io::lock(&self.term)
    }

    pub fn modes(&self) -> Modes {
        *self.term().modes()
    }

    /// Title for tabs and the session strip: the program's title, else the shell's name.
    pub fn title(&self) -> String {
        let t = self.term();
        match t.title() {
            "" => self.shell_name().to_owned(),
            title => title.to_owned(),
        }
    }

    pub fn shell_name(&self) -> &str {
        self.shell.as_ref().map_or(self.shell_id.as_str(), |s| s.name.as_str())
    }

    pub fn shell_id(&self) -> &str {
        &self.shell_id
    }

    /// The folder the shell is in, as far as known (reported by the shell, else where it started).
    pub fn folder(&self) -> PathBuf {
        self.term().cwd().map_or_else(|| self.dir.clone(), PathBuf::from)
    }

    /// Changes the shell's folder (the shell follows the tab). Skipped while a full-screen program runs.
    pub fn follow(&mut self, path: &std::path::Path) {
        let family = self.shell.as_ref().map_or(ShellFamily::Other, |s| s.family);
        if self.tx.is_none() || self.modes().alt_screen {
            self.dir = path.to_path_buf();
            return;
        }
        if let Some(cmd) = shell::cd_command(family, &path.to_string_lossy()) {
            self.write(cmd.into_bytes());
        }
    }

    /// Ends the shell and starts a new one of the same kind in its folder.
    pub fn restart(&mut self) {
        let mut fresh = TermSession::new(&self.shell_id, self.folder());
        fresh.id = self.id;
        *self = fresh; // dropping the old session ends its shell
    }

    /// Repaints go to the window `ctx` belongs to (it changes when the tab moves to another window).
    pub fn rebind(&mut self, ctx: &egui::Context) {
        if let Ok(mut c) = self.shared.ctx.lock() {
            *c = Some(ctx.clone());
        }
    }
}

impl Drop for TermSession {
    fn drop(&mut self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Ctl::Kill);
        }
    }
}

/// Sessions between two windows (a tab is being moved).
static PARKED: Mutex<Vec<TermSession>> = Mutex::new(Vec::new());

/// Keeps `session` running while its tab moves to another window; returns the key to pick it up with.
pub fn park(session: TermSession) -> u64 {
    let id = session.id;
    PARKED.lock().unwrap_or_else(|e| e.into_inner()).push(session);
    id
}

/// Takes a parked session back (in the window that received its tab).
pub fn unpark(id: u64) -> Option<TermSession> {
    let mut parked = PARKED.lock().unwrap_or_else(|e| e.into_inner());
    let i = parked.iter().position(|s| s.id == id)?;
    Some(parked.swap_remove(i))
}
