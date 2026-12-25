//! Shells in a pseudo terminal the system opened ([`PtyPair`]): the shell becomes a session leader with the PTY as its controlling
//! terminal, filemar keeps the master side. Shells are found in `/etc/shells`, the user's `$SHELL` first.

use crate::pty::{PtyControl, PtySize, SpawnedPty};
use crate::types::Locale;
use filemar_core::launch::{ShellFamily, ShellId, ShellInfo, ShellName};
use rustix::fd::{AsFd, BorrowedFd, OwnedFd};
use rustix::process::{Pid, Signal};
use rustix::termios::Winsize;
use std::fs::File;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Entries of `/etc/shells` that are not interactive shells (systemd-homed's fallback shell only waits for the
/// home directory and ends).
const NOT_SHELLS: &[&str] =
    &["nologin", "false", "true", "git-shell", "rbash", "tmux", "screen", "sync", "systemd-home-fallback-shell"];

pub(crate) fn shells() -> Vec<ShellInfo> {
    let mut paths: Vec<PathBuf> = std::env::var_os("SHELL").map(PathBuf::from).into_iter().collect();
    let listed = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    paths.extend(listed.lines().map(str::trim).filter(|l| l.starts_with('/')).map(PathBuf::from));
    paths.push(PathBuf::from("/bin/sh"));
    let mut shells: Vec<ShellInfo> = Vec::new();
    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue };
        let id = ShellId::Detected(name.clone());
        if NOT_SHELLS.iter().any(|n| name.ends_with(n)) || shells.iter().any(|s| s.id == id) || !is_executable(&path) {
            continue;
        }
        let family = ShellFamily::of_program(&path);
        shells.push(ShellInfo { id, name: ShellName::Own(name), program: path, args: Vec::new(), family });
    }
    shells
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn winsize(size: PtySize) -> Winsize {
    Winsize { ws_row: size.rows, ws_col: size.cols, ws_xpixel: 0, ws_ypixel: 0 }
}

/// Both sides of a new pseudo terminal, each closed in programs filemar starts.
pub(crate) struct PtyPair {
    pub(crate) master: OwnedFd,
    pub(crate) slave: OwnedFd,
}

/// Makes `command` the leader of a session (and process group) of its own, with `terminal` as its standard input and
/// controlling terminal.
pub(crate) fn lead_terminal(command: &mut Command, terminal: OwnedFd) {
    command.stdin(Stdio::from(terminal));
    // SAFETY: runs in the forked child before exec; setsid and the ioctl are plain system calls (no allocation,
    // no locks), which is what `pre_exec` allows.
    unsafe {
        command.pre_exec(|| {
            rustix::process::setsid()?;
            // stdin is the slave side already: make it the controlling terminal of the new session.
            rustix::process::ioctl_tiocsctty(BorrowedFd::borrow_raw(0))?;
            Ok(())
        });
    }
}

/// Starts `shell` in the pseudo terminal `pair`, in the folder `dir`. `locale` is the shell's `LANG` where filemar's own
/// environment names no locale (`None`: it stays without).
pub(crate) fn spawn(
    pair: PtyPair,
    shell: &ShellInfo,
    dir: &Path,
    size: PtySize,
    locale: Option<&Locale>,
) -> io::Result<SpawnedPty> {
    let PtyPair { master, slave } = pair;
    rustix::termios::tcsetwinsize(&master, winsize(size))?;

    let mut cmd = Command::new(&shell.program);
    cmd.args(&shell.args)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("TERM_PROGRAM", filemar_core::APP_NAME)
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .stdout(Stdio::from(slave.try_clone()?))
        .stderr(Stdio::from(slave.try_clone()?));
    if let Some(locale) = locale {
        cmd.env("LANG", locale.as_str());
    }
    if dir.is_dir() {
        cmd.current_dir(dir);
    }
    lead_terminal(&mut cmd, slave);
    let mut child = cmd.spawn()?;
    // `cmd` holds the parent's copies of the slave side: drop them, so reading the master ends when the shell exits.
    drop(cmd);
    let pid = Pid::from_child(&child);
    let exited = Arc::new(AtomicBool::new(false));
    let done = exited.clone();
    std::thread::Builder::new().name("pty-reap".into()).spawn(move || {
        let _ = child.wait();
        done.store(true, Ordering::Release);
    })?;
    let reader = File::from(master.try_clone()?);
    let writer = File::from(master.try_clone()?);
    let control = UnixPty { master, pid, exited };
    Ok(SpawnedPty { reader: Box::new(EioIsEof(reader)), writer: Box::new(writer), control: Box::new(control) })
}

struct UnixPty {
    master: OwnedFd,
    pid: Pid,
    exited: Arc<AtomicBool>,
}

impl PtyControl for UnixPty {
    fn resize(&self, size: PtySize) -> io::Result<()> {
        rustix::termios::tcsetwinsize(self.master.as_fd(), winsize(size))?;
        Ok(())
    }

    fn shell_in_foreground(&self) -> bool {
        // The shell leads the session, so its process group has its pid; a shell with job control hands the
        // terminal to the group of the program it runs and takes it back at its prompt.
        !self.exited.load(Ordering::Acquire)
            && rustix::termios::tcgetpgrp(self.master.as_fd()).is_ok_and(|group| group == self.pid)
    }

    fn kill(&self) {
        // The shell leads its own process group (setsid): hang up everything running in the terminal.
        if !self.exited.load(Ordering::Acquire) {
            let _ = rustix::process::kill_process_group(self.pid, Signal::HUP);
        }
    }
}

impl Drop for UnixPty {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Reading the master side fails with EIO once no process has the slave side open: that is the normal end.
struct EioIsEof(File);

impl io::Read for EioIsEof {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.0.read(buf) {
            Err(e) if e.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error()) => Ok(0),
            other => other,
        }
    }
}

/// The kernel's host name (what `$HOSTNAME` holds and shells write in their `file://host/path` folder reports).
pub(crate) fn host_names() -> Vec<String> {
    let name = rustix::system::uname().nodename().to_string_lossy().into_owned();
    if name.is_empty() { Vec::new() } else { vec![name] }
}
