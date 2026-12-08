//! One shell without GPUI: the process (started once its view has a size), its emulator ([`filemar_term::Term`]) and
//! the threads that connect them ([`super::io`]). Ending the shell: [`Shell::restart`] or dropping it.

use super::io::{self, Ctl, IoShared, ShellState, Wake};
use filemar_core::launch::{self, ShellFamily, ShellId, ShellInfo};
use filemar_fs::path::LocalPath;
use filemar_platform::pty::PtySize;
use filemar_term::{DEFAULT_SCROLLBACK, Modes, ScreenKind, Term};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};

/// The system's home folder, where a shell starts that has no folder on this computer; `None` when none is known
/// (the shell cannot start then and says so).
pub(crate) fn home_folder() -> Option<LocalPath> {
    std::env::home_dir().filter(|home| !home.as_os_str().is_empty()).map(LocalPath::from_system)
}

/// A new emulator that takes a folder reported by the shell only from this computer (not from a server it went to).
fn new_term() -> Term {
    let mut term = Term::new(80, 24, DEFAULT_SCROLLBACK);
    term.set_local_hosts(filemar_platform::current().system().host_names());
    term
}

pub(crate) struct Shell {
    /// The shell named by the settings or the session (`None`: the default one); resolved against the detected
    /// shells when starting.
    id: Option<ShellId>,
    /// The detected shell it resolved to (once started).
    info: Option<ShellInfo>,
    /// Folder the shell started in; `None`: no folder known (no home folder), the shell cannot start.
    dir: Option<LocalPath>,
    term: Arc<Mutex<Term>>,
    shared: Arc<IoShared>,
    /// Input, resizes and the end for the shell's threads (while it runs).
    tx: Option<Sender<Ctl>>,
    /// Wakes the session's output pump; handed to each new start.
    wake: Wake,
}

impl Shell {
    pub(super) fn new(id: Option<ShellId>, dir: Option<LocalPath>, wake: Wake) -> Shell {
        Shell {
            id,
            info: None,
            dir,
            term: Arc::new(Mutex::new(new_term())),
            shared: IoShared::new(wake.clone()),
            tx: None,
            wake,
        }
    }

    pub(crate) fn started(&self) -> bool {
        self.tx.is_some() || self.shared.state() == ShellState::Failed
    }

    /// Starts the shell once the shells are known and the view has its size (called when the view is laid out).
    pub(crate) fn ensure_started(&mut self, shells: Option<&[ShellInfo]>, size: PtySize) {
        if self.started() {
            return;
        }
        let Some(shells) = shells else { return };
        let Some(info) = launch::find_shell(shells, self.id.as_ref()).cloned() else {
            io::fail(&self.term, &self.shared, filemar_i18n::t("terminal.no_shell_found"));
            return;
        };
        let Some(dir) = self.dir.clone() else {
            io::fail(&self.term, &self.shared, filemar_i18n::t("terminal.no_start_folder"));
            return;
        };
        self.id = Some(info.id.clone());
        io::lock(&self.term).resize(size.cols as usize, size.rows as usize);
        let tx = io::start(info.clone(), dir, size, self.term.clone(), self.shared.clone());
        self.info = Some(info);
        self.tx = Some(tx);
    }

    /// The shell process ended by itself (not a failed start): its session can go.
    pub(crate) fn exited(&self) -> bool {
        self.shared.state() == ShellState::Exited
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

    pub(crate) fn term(&self) -> MutexGuard<'_, Term> {
        io::lock(&self.term)
    }

    pub(crate) fn modes(&self) -> Modes {
        *self.term().modes()
    }

    /// Title for tabs and the session strip: the program's title, else the shell's name.
    pub(crate) fn title(&self) -> String {
        let t = self.term();
        match t.title() {
            "" => self.name().to_owned(),
            title => title.to_owned(),
        }
    }

    pub(crate) fn name(&self) -> &str {
        match (&self.info, &self.id) {
            (Some(info), _) => info.name.text(),
            (None, Some(ShellId::Detected(name) | ShellId::Custom(name))) => name,
            (None, None) => "",
        }
    }

    pub(crate) fn id(&self) -> Option<&ShellId> {
        self.id.as_ref()
    }

    /// The folder the shell is in, as far as known (reported by the shell, else where it started).
    pub(crate) fn folder(&self) -> Option<LocalPath> {
        // The shell reports its own folder.
        self.term().cwd().map(LocalPath::from_system).or_else(|| self.dir.clone())
    }

    /// Changes the shell's folder (a shell tab navigated by the user). Skipped while a program runs in the shell (the
    /// writer thread asks the platform; a full-screen program is known here) and for a path that cannot be typed
    /// safely ([`launch::cd_command`], which also empties the input line first).
    pub(crate) fn follow(&mut self, path: &LocalPath) {
        let family = self.info.as_ref().map_or(ShellFamily::Other, |s| s.family);
        if self.tx.is_none() || self.modes().screen == ScreenKind::Alternate {
            self.dir = Some(path.clone());
            return;
        }
        if let (Some(cmd), Some(tx)) = (launch::cd_command(family, path), &self.tx) {
            let _ = tx.send(Ctl::Command(cmd.into_bytes()));
        }
    }

    /// Ends the shell; a new one of the same kind starts in its folder when it is shown next.
    pub(crate) fn restart(&mut self) {
        self.kill();
        self.dir = self.folder();
        self.info = None;
        self.term = Arc::new(Mutex::new(new_term()));
        self.shared = IoShared::new(self.wake.clone());
    }

    fn kill(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Ctl::Kill);
        }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.kill();
    }
}
