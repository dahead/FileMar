//! The threads of one shell: a starter that spawns the shell and then applies resizes and ends it, a writer that
//! writes the input (a program that does not read can block it for good, so it has a thread of its own), and a
//! reader that feeds the shell's output into the emulator (parsing stays off the UI thread) and wakes the session.

use filemar_core::launch::ShellInfo;
use filemar_fs::path::LocalPath;
use filemar_platform::pty::{PtyControl, PtySize, SpawnedPty};
use filemar_term::Term;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

/// Messages to the starter/writer thread.
pub(super) enum Ctl {
    Write(Vec<u8>),
    /// A command for the shell itself (`cd`): written only while the shell has the terminal, never into a program
    /// running in it (a Python prompt, ssh, a password question).
    Command(Vec<u8>),
    Resize(PtySize),
    Kill,
}

/// Called by the I/O threads when there is new output (or the shell ended).
pub(super) type Wake = Arc<dyn Fn() + Send + Sync>;

/// How far a shell is. Its byte form lets the shell's threads hand it over in an atomic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum ShellState {
    /// Not started yet, or started and its output still open.
    Running = 0,
    /// The shell's output ended: it exited or was killed.
    Exited = 1,
    /// The shell could not be started; the terminal shows why.
    Failed = 2,
}

impl TryFrom<u8> for ShellState {
    type Error = u8;

    fn try_from(byte: u8) -> Result<ShellState, u8> {
        [ShellState::Running, ShellState::Exited, ShellState::Failed]
            .into_iter()
            .find(|state| *state as u8 == byte)
            .ok_or(byte)
    }
}

/// State shared between a session and its threads.
pub(super) struct IoShared {
    /// Wakes the session on the UI thread (it merges wake-ups and redraws once).
    wake: Wake,
    /// A [`ShellState`] as its byte.
    state: AtomicU8,
}

impl IoShared {
    pub(super) fn new(wake: Wake) -> Arc<IoShared> {
        Arc::new(IoShared { wake, state: AtomicU8::new(ShellState::Running as u8) })
    }

    fn repaint(&self) {
        (self.wake)();
    }

    pub(super) fn state(&self) -> ShellState {
        // Only `ShellState` bytes are ever stored.
        ShellState::try_from(self.state.load(Ordering::Acquire)).unwrap_or(ShellState::Failed)
    }

    /// The shell's output ended; a failed start stays a failed start.
    fn set_exited(&self) {
        let (running, exited) = (ShellState::Running as u8, ShellState::Exited as u8);
        let _ = self.state.compare_exchange(running, exited, Ordering::AcqRel, Ordering::Acquire);
    }

    fn set_failed(&self) {
        self.state.store(ShellState::Failed as u8, Ordering::Release);
    }
}

pub(super) fn lock(term: &Mutex<Term>) -> MutexGuard<'_, Term> {
    // A panic while parsing leaves a usable grid behind; keep showing it.
    term.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts `shell` in `dir` on a background thread; returns the channel for input, resizes and ending it.
pub(super) fn start(
    shell: ShellInfo,
    dir: LocalPath,
    size: PtySize,
    term: Arc<Mutex<Term>>,
    shared: Arc<IoShared>,
) -> Sender<Ctl> {
    let platform = filemar_platform::current();
    let (tx, rx) = mpsc::channel();
    let replies = tx.clone();
    let thread_shared = shared.clone();
    let spawned = filemar_ui_base::worker::service("terminal", move || {
        let shared = thread_shared;
        let SpawnedPty { reader, writer, control } = match platform.shells().spawn_shell(&shell, &dir, size) {
            Ok(pty) => pty,
            Err(e) => {
                fail(&term, &shared, &filemar_i18n::tf!("terminal.could_not_start", shell.name, e));
                return;
            }
        };
        let (out_term, out_shared) = (term.clone(), shared.clone());
        let read = filemar_ui_base::worker::service("terminal-read", move || {
            read_output(reader, out_term, out_shared, replies)
        });
        if read.is_err() {
            fail(&term, &shared, filemar_i18n::t("terminal.could_not_read_shells"));
            return;
        }
        serve(rx, writer, control.as_ref());
    });
    if spawned.is_err() {
        fail_now(&shared);
    }
    tx
}

/// Handles the session's messages until it ends the shell (or drops its sender), then ends the shell. Input goes to
/// a writer thread: a large paste into a program that does not read blocks there, while resizes and the end still
/// get through.
fn serve(rx: mpsc::Receiver<Ctl>, mut writer: Box<dyn Write + Send>, control: &dyn PtyControl) {
    let (input, pending) = mpsc::channel::<Vec<u8>>();
    let spawned = filemar_ui_base::worker::service("terminal-write", move || {
        for bytes in pending {
            if writer.write_all(&bytes).and_then(|_| writer.flush()).is_err() {
                break;
            }
        }
    });
    if spawned.is_err() {
        control.kill();
        return;
    }
    for msg in rx {
        match msg {
            Ctl::Write(bytes) => {
                if input.send(bytes).is_err() {
                    break;
                }
            }
            Ctl::Command(bytes) => {
                if control.shell_in_foreground() && input.send(bytes).is_err() {
                    break;
                }
            }
            Ctl::Resize(size) => {
                let _ = control.resize(size);
            }
            Ctl::Kill => break,
        }
    }
    // Ending the shell also ends a write blocked in it (the terminal goes away).
    control.kill();
}

fn read_output(mut reader: Box<dyn Read + Send>, term: Arc<Mutex<Term>>, shared: Arc<IoShared>, tx: Sender<Ctl>) {
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let replies = {
            let mut t = lock(&term);
            t.feed(&buf[..n]);
            t.take_responses()
        };
        if !replies.is_empty() {
            let _ = tx.send(Ctl::Write(replies));
        }
        shared.repaint();
    }
    shared.set_exited();
    shared.repaint();
}

/// Shows `message` in the terminal and marks the session as failed (it stays open so the message can be read).
pub(super) fn fail(term: &Mutex<Term>, shared: &IoShared, message: &str) {
    lock(term).feed(format!("\x1b[31m{message}\x1b[0m\r\n").as_bytes());
    fail_now(shared);
}

fn fail_now(shared: &IoShared) {
    shared.set_failed();
    shared.repaint();
}
