//! The threads of one shell: a starter that spawns the shell and then applies resizes and ends it, a writer that
//! writes the input (a program that does not read can block it for good, so it has a thread of its own), and a
//! reader that feeds the shell's output into the emulator (parsing stays off the UI thread) and wakes the session.

use filemar_core::terminal::Term;
use filemar_core::terminal::shell::ShellInfo;
use filemar_platform::Platform;
use filemar_platform::pty::{PtyControl, PtySize, SpawnedPty};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

/// Messages to the starter/writer thread.
pub enum Ctl {
    Write(Vec<u8>),
    /// A command for the shell itself (`cd`): written only while the shell has the terminal, never into a program
    /// running in it (a Python prompt, ssh, a password question).
    Command(Vec<u8>),
    Resize(PtySize),
    Kill,
}

/// State shared between a session and its threads.
pub struct IoShared {
    /// Wakes the session on the UI thread (it merges wake-ups and redraws once).
    wake: super::Wake,
    /// The shell's output ended (it exited or was killed).
    pub exited: AtomicBool,
    /// The shell could not be started; the terminal shows why.
    pub failed: AtomicBool,
}

impl IoShared {
    pub fn new(wake: super::Wake) -> Arc<IoShared> {
        Arc::new(IoShared { wake, exited: AtomicBool::new(false), failed: AtomicBool::new(false) })
    }

    pub fn repaint(&self) {
        (self.wake)();
    }
}

pub fn lock(term: &Mutex<Term>) -> MutexGuard<'_, Term> {
    // A panic while parsing leaves a usable grid behind; keep showing it.
    term.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts `shell` in `dir` on a background thread; returns the channel for input, resizes and ending it.
pub fn start(
    platform: &'static dyn Platform,
    shell: ShellInfo,
    dir: PathBuf,
    size: PtySize,
    term: Arc<Mutex<Term>>,
    shared: Arc<IoShared>,
) -> Sender<Ctl> {
    let (tx, rx) = mpsc::channel();
    let replies = tx.clone();
    let thread_shared = shared.clone();
    let spawned = std::thread::Builder::new().name("terminal".into()).spawn(move || {
        let shared = thread_shared;
        let SpawnedPty { reader, writer, control } = match platform.spawn_shell(&shell, &dir, size) {
            Ok(pty) => pty,
            Err(e) => {
                fail(&term, &shared, &filemar_core::tf!("Could not start {}: {}", shell.name, e));
                return;
            }
        };
        let (out_term, out_shared) = (term.clone(), shared.clone());
        let read = std::thread::Builder::new()
            .name("terminal-read".into())
            .spawn(move || read_output(reader, out_term, out_shared, replies));
        if read.is_err() {
            fail(&term, &shared, filemar_core::i18n::t("Could not read the shell's output."));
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
    let spawned = std::thread::Builder::new().name("terminal-write".into()).spawn(move || {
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
    shared.exited.store(true, Ordering::Release);
    shared.repaint();
}

/// Shows `message` in the terminal and marks the session as failed (it stays open so the message can be read).
pub fn fail(term: &Mutex<Term>, shared: &IoShared, message: &str) {
    lock(term).feed(format!("\x1b[31m{message}\x1b[0m\r\n").as_bytes());
    fail_now(shared);
}

fn fail_now(shared: &IoShared) {
    shared.failed.store(true, Ordering::Release);
    shared.exited.store(true, Ordering::Release);
    shared.repaint();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Input of a program that never reads: every write blocks until the test ends.
    struct Stuck(mpsc::Receiver<()>);

    impl Write for Stuck {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            let _ = self.0.recv();
            Err(std::io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct Control(Mutex<Sender<&'static str>>);

    impl PtyControl for Control {
        fn resize(&self, _: PtySize) -> std::io::Result<()> {
            let _ = self.0.lock().unwrap().send("resize");
            Ok(())
        }

        fn shell_in_foreground(&self) -> bool {
            true
        }

        fn kill(&self) {
            let _ = self.0.lock().unwrap().send("kill");
        }
    }

    #[test]
    fn a_blocked_write_does_not_hold_up_resize_and_kill() {
        let (_release, stuck) = mpsc::channel();
        let (events, seen) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || serve(rx, Box::new(Stuck(stuck)), &Control(Mutex::new(events))));
        tx.send(Ctl::Write(vec![b'x'; 1 << 20])).unwrap();
        tx.send(Ctl::Resize(PtySize { rows: 30, cols: 100 })).unwrap();
        tx.send(Ctl::Kill).unwrap();
        let wait = Duration::from_secs(5);
        assert_eq!(seen.recv_timeout(wait), Ok("resize"));
        assert_eq!(seen.recv_timeout(wait), Ok("kill"));
    }
}
