//! Opens Linux' Unix 98 pseudo terminals for the shells.

use crate::unix::pty::PtyPair;
use rustix::fd::OwnedFd;
use rustix::pty::OpenptFlags;
use std::io;

pub(super) fn open() -> io::Result<PtyPair> {
    let master = rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC)?;
    rustix::pty::grantpt(&master)?;
    rustix::pty::unlockpt(&master)?;
    let slave = open_slave(&master)?;
    Ok(PtyPair { master, slave })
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
