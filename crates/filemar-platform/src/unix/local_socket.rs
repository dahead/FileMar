//! Local sockets: Unix sockets with a path in a folder only this user can enter; the system says where that is
//! and who is at the other end ([`SocketRules`]). The other end of every connection must be a process of the same
//! user.

use crate::NativeSockets;
use rustix::fs::{FlockOperation, flock};
use std::fs::{DirBuilder, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The permission bits of group and others.
const OTHERS: u32 = 0o077;

/// What differs between the systems about their local sockets.
pub(crate) trait SocketRules {
    /// Longest socket path the kernel takes (`sun_path` without its final zero).
    const MAX_PATH: usize;

    /// The folder for the sockets of the user `uid`; it is made when it is missing.
    fn folder(uid: u32) -> PathBuf;

    /// The user the process at the other end of `stream` runs as.
    fn peer_uid(stream: &UnixStream) -> io::Result<u32>;
}

/// Part of a name that keeps sessions apart: none, as the sockets' folder is the user's in every session.
pub(crate) fn session_tag() -> String {
    String::new()
}

/// A listening socket; its file is removed on drop.
pub(crate) struct Listener {
    inner: UnixListener,
    path: PathBuf,
}

impl Listener {
    /// Listens as `name`. Fails with `AddrInUse` while another process listens under this name; the file a
    /// process that crashed left behind is replaced.
    pub(crate) fn bind(name: &str) -> io::Result<Listener> {
        bind_in(&private_dir()?, name)
    }

    /// The next connection of a process of this user (others are closed unanswered).
    pub(crate) fn accept(&self) -> io::Result<Stream> {
        loop {
            let (stream, _) = self.inner.accept()?;
            // A listener that does not block hands its mode to the connections on some systems; ours block.
            stream.set_nonblocking(false)?;
            if same_user(&stream) {
                return Ok(Stream(stream));
            }
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// One connection. `&Stream` reads and writes too, so two threads can share it.
pub struct Stream(UnixStream);

impl Stream {
    /// Connects to the process listening as `name`.
    pub fn connect(name: &str) -> io::Result<Stream> {
        connect_in(&private_dir()?, name)
    }

    /// Reads fail with `WouldBlock` / `TimedOut` when nothing arrives for `timeout`.
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.0.set_read_timeout(timeout)
    }

    /// Ends a served connection after its answer. Nothing to wait for here: a socket closed by the server keeps
    /// what it wrote readable for the client.
    pub fn finish(&self) {}
}

impl Read for &Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&self.0).read(buf)
    }
}

impl Write for &Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&self.0).write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&self.0).flush()
    }
}

fn bind_in(dir: &Path, name: &str) -> io::Result<Listener> {
    let path = socket_path(dir, name)?;
    // One lock for the folder while a name is taken: without it two starting processes could both find a stale
    // file, and the second would remove the socket the first has just created.
    let lock = File::options().create(true).truncate(false).write(true).open(dir.join(".lock"))?;
    flock(&lock, FlockOperation::LockExclusive)?;
    if UnixStream::connect(&path).is_ok() {
        return Err(io::ErrorKind::AddrInUse.into());
    }
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let inner = UnixListener::bind(&path)?;
    Ok(Listener { inner, path })
}

fn connect_in(dir: &Path, name: &str) -> io::Result<Stream> {
    let stream = UnixStream::connect(socket_path(dir, name)?)?;
    if !same_user(&stream) {
        return Err(crate::PlatformError::PeerOfOtherUser.into());
    }
    Ok(Stream(stream))
}

fn socket_path(dir: &Path, name: &str) -> io::Result<PathBuf> {
    if name.is_empty() || name.starts_with('.') || name.contains('/') {
        return Err(crate::PlatformError::NotSocketName.into());
    }
    let path = dir.join(name);
    if path.as_os_str().len() > NativeSockets::MAX_PATH {
        return Err(crate::PlatformError::SocketPathTooLong.into());
    }
    Ok(path)
}

/// Whether the process at the other end runs as this user.
fn same_user(stream: &UnixStream) -> bool {
    NativeSockets::peer_uid(stream).is_ok_and(|uid| uid == rustix::process::getuid().as_raw())
}

/// The folder of filemar's sockets: created for this user alone, refused when somebody else owns it or may enter.
fn private_dir() -> io::Result<PathBuf> {
    let uid = rustix::process::getuid().as_raw();
    let dir = NativeSockets::folder(uid);
    ensure_private(&dir, uid)?;
    Ok(dir)
}

fn ensure_private(dir: &Path, uid: u32) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    // Not followed: a link somebody else put there is not our folder.
    let meta = std::fs::symlink_metadata(dir)?;
    let open_to_others = meta.mode() & OTHERS != 0;
    if !meta.is_dir() || meta.uid() != uid || open_to_others {
        return Err(crate::PlatformError::SocketFolderNotPrivate(dir.to_path_buf()).into());
    }
    Ok(())
}
