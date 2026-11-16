//! Local sockets on Linux: Unix sockets with a path in a folder only this user can enter
//! (`$XDG_RUNTIME_DIR/filemar`, else `/tmp/filemar-<uid>`). Abstract sockets have no owner: every local user could
//! connect to them or take a name first. The other end of every connection must be a process of the same user.

use rustix::fs::{FlockOperation, Mode, flock};
use rustix::net::sockopt::socket_peercred;
use std::fs::{DirBuilder, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Longest socket path the kernel takes (`sun_path` with its final zero).
const MAX_PATH: usize = 107;

/// Part of a name that keeps sessions apart: none on Linux (the runtime folder is the user's in every session).
pub fn session_tag() -> String {
    String::new()
}

/// A listening socket; its file is removed on drop.
pub struct Listener {
    inner: UnixListener,
    path: PathBuf,
}

impl Listener {
    /// Listens as `name`. Fails with `AddrInUse` while another process listens under this name; the file a
    /// process that crashed left behind is replaced.
    pub fn bind(name: &str) -> io::Result<Listener> {
        bind_in(&private_dir()?, name)
    }

    /// The next connection of a process of this user (others are closed unanswered).
    pub fn accept(&self) -> io::Result<Stream> {
        loop {
            let (stream, _) = self.inner.accept()?;
            // A listener that does not block hands its mode to the connections on some systems; ours block.
            stream.set_nonblocking(false)?;
            if same_user(&stream) {
                return Ok(Stream(stream));
            }
        }
    }

    /// With `true`, [`Listener::accept`] returns `WouldBlock` instead of waiting.
    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.inner.set_nonblocking(nonblocking)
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
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the socket belongs to another user"));
    }
    Ok(Stream(stream))
}

fn socket_path(dir: &Path, name: &str) -> io::Result<PathBuf> {
    if name.is_empty() || name.starts_with('.') || name.contains('/') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a socket name"));
    }
    let path = dir.join(name);
    if path.as_os_str().len() > MAX_PATH {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the socket path is too long"));
    }
    Ok(path)
}

/// Whether the process at the other end runs as this user.
fn same_user(stream: &UnixStream) -> bool {
    socket_peercred(stream).is_ok_and(|peer| peer.uid == rustix::process::getuid())
}

/// The folder of filemar's sockets: created for this user alone, refused when somebody else owns it or may enter.
fn private_dir() -> io::Result<PathBuf> {
    let uid = rustix::process::getuid().as_raw();
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|dir| dir.is_absolute());
    let dir = match runtime {
        Some(runtime) => runtime.join(filemar_core::APP_NAME),
        None => std::env::temp_dir().join(format!("{}-{uid}", filemar_core::APP_NAME)),
    };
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
    let open_to_others = Mode::from_raw_mode(meta.mode()).intersects(Mode::RWXG | Mode::RWXO);
    if !meta.is_dir() || meta.uid() != uid || open_to_others {
        let text = format!("{} is not a folder of this user alone", dir.display());
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, text));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_name_is_taken_once_and_free_again_after_the_listener() {
        let dir = tempfile::tempdir().unwrap();
        let first = bind_in(dir.path(), "a.sock").unwrap();
        let second = bind_in(dir.path(), "a.sock").map(|_| ()).unwrap_err();
        assert_eq!(second.kind(), io::ErrorKind::AddrInUse);
        drop(first);
        assert!(!dir.path().join("a.sock").exists());
        bind_in(dir.path(), "a.sock").unwrap();
    }

    #[test]
    fn the_file_of_a_crashed_process_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        // A socket file nobody listens on, as a process that was killed leaves it.
        drop(UnixListener::bind(dir.path().join("a.sock")).unwrap());
        let listener = bind_in(dir.path(), "a.sock").unwrap();
        let mut client = &connect_in(dir.path(), "a.sock").unwrap();
        client.write_all(b"x").unwrap();
        let mut byte = [0u8; 1];
        (&listener.accept().unwrap()).read_exact(&mut byte).unwrap();
        assert_eq!(&byte, b"x");
    }

    #[test]
    fn a_silent_client_times_out() {
        let dir = tempfile::tempdir().unwrap();
        let listener = bind_in(dir.path(), "a.sock").unwrap();
        let _client = connect_in(dir.path(), "a.sock").unwrap();
        let conn = listener.accept().unwrap();
        conn.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
        let error = (&conn).read(&mut [0u8; 1]).unwrap_err();
        assert!(matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut));
    }

    #[test]
    fn a_folder_others_can_enter_is_refused() {
        let uid = rustix::process::getuid().as_raw();
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("sockets");
        ensure_private(&dir, uid).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(ensure_private(&dir, uid).is_err());
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(ensure_private(&dir, uid + 1).is_err(), "a folder of another user");
        let link = base.path().join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(ensure_private(&link, uid).is_err());
    }

    #[test]
    fn names_stay_inside_the_folder() {
        let dir = Path::new("/run/user/1000/filemar");
        assert!(socket_path(dir, "../x").is_err());
        assert!(socket_path(dir, ".lock").is_err());
        assert!(socket_path(dir, &"x".repeat(120)).is_err());
        assert!(socket_path(dir, "filemar.sock").is_ok());
    }
}
