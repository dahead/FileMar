//! Shells in a Unix 98 pseudo terminal: the shell becomes a session leader with the PTY as its controlling
//! terminal, filemar keeps the master side. Shells are found in `/etc/shells`, the user's `$SHELL` first.

use crate::pty::{PtyControl, PtySize, SpawnedPty};
use filemar_core::terminal::shell::{ShellFamily, ShellInfo};
use rustix::fd::{AsFd, BorrowedFd, OwnedFd};
use rustix::process::{Pid, Signal};
use rustix::pty::OpenptFlags;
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

pub fn shells() -> Vec<ShellInfo> {
    let mut paths: Vec<PathBuf> = std::env::var_os("SHELL").map(PathBuf::from).into_iter().collect();
    let listed = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    paths.extend(listed.lines().map(str::trim).filter(|l| l.starts_with('/')).map(PathBuf::from));
    paths.push(PathBuf::from("/bin/sh"));
    let mut shells: Vec<ShellInfo> = Vec::new();
    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue };
        if NOT_SHELLS.iter().any(|n| name.ends_with(n)) || shells.iter().any(|s| s.id == name) || !is_executable(&path)
        {
            continue;
        }
        let family = match name.as_str() {
            "fish" => ShellFamily::Fish,
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "mksh" | "oksh" | "yash" | "ash" | "busybox" => ShellFamily::Posix,
            _ => ShellFamily::Other,
        };
        shells.push(ShellInfo { id: name.clone(), name, program: path, args: Vec::new(), family });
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

/// The slave side of `master`: `TIOCGPTPEER` where the kernel has it (no path lookup), else by name.
fn open_slave(master: &OwnedFd) -> io::Result<OwnedFd> {
    let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC;
    if let Ok(fd) = rustix::pty::ioctl_tiocgptpeer(master, flags) {
        return Ok(fd);
    }
    let name = rustix::pty::ptsname(master, Vec::new())?;
    let oflags = rustix::fs::OFlags::RDWR | rustix::fs::OFlags::NOCTTY | rustix::fs::OFlags::CLOEXEC;
    Ok(rustix::fs::open(name.as_c_str(), oflags, rustix::fs::Mode::empty())?)
}

pub fn spawn(shell: &ShellInfo, dir: &Path, size: PtySize) -> io::Result<SpawnedPty> {
    let master = rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC)?;
    rustix::pty::grantpt(&master)?;
    rustix::pty::unlockpt(&master)?;
    rustix::termios::tcsetwinsize(&master, winsize(size))?;
    let slave = open_slave(&master)?;

    let mut cmd = Command::new(&shell.program);
    cmd.args(&shell.args)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("TERM_PROGRAM", filemar_core::APP_NAME)
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .stdin(Stdio::from(slave.try_clone()?))
        .stdout(Stdio::from(slave.try_clone()?))
        .stderr(Stdio::from(slave));
    if dir.is_dir() {
        cmd.current_dir(dir);
    }
    // SAFETY: runs in the forked child before exec; setsid and the ioctl are plain system calls (no allocation,
    // no locks), which is what `pre_exec` allows.
    unsafe {
        cmd.pre_exec(|| {
            rustix::process::setsid()?;
            // stdin is the slave side already: make it the controlling terminal of the new session.
            rustix::process::ioctl_tiocsctty(BorrowedFd::borrow_raw(0))?;
            Ok(())
        });
    }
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
    let control = LinuxPty { master, pid, exited };
    Ok(SpawnedPty { reader: Box::new(EioIsEof(reader)), writer: Box::new(writer), control: Box::new(control) })
}

struct LinuxPty {
    master: OwnedFd,
    pid: Pid,
    exited: Arc<AtomicBool>,
}

impl PtyControl for LinuxPty {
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

impl Drop for LinuxPty {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::time::{Duration, Instant};

    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "timed out: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// At its prompt the shell has the terminal; while a program it started runs, that program has it.
    #[test]
    fn a_running_program_takes_the_foreground() {
        let Some(shell) = shells().into_iter().find(|s| s.family == ShellFamily::Posix) else { return };
        let dir = std::env::temp_dir();
        let SpawnedPty { reader, mut writer, control } = spawn(&shell, &dir, PtySize { cols: 80, rows: 24 }).unwrap();
        // Keep the output drained, as the terminal does.
        std::thread::spawn(move || std::io::copy(&mut { reader }, &mut std::io::sink()));
        wait_for("the shell at its prompt", || control.shell_in_foreground());
        writer.write_all(b" sleep 30\r").unwrap();
        wait_for("sleep in the foreground", || !control.shell_in_foreground());
        writer.write_all(b"\x03").unwrap();
        wait_for("the shell back at its prompt", || control.shell_in_foreground());
        control.kill();
    }
}
