//! macOS' part of the local sockets: they lie in `filemar-<uid>` in the temporary folder, which macOS gives every user
//! an own one of (`$TMPDIR`).

use crate::unix::local_socket::SocketRules;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

pub(crate) struct MacSockets;

impl SocketRules for MacSockets {
    const MAX_PATH: usize = 103;

    fn folder(uid: u32) -> PathBuf {
        std::env::temp_dir().join(format!("{}-{uid}", filemar_core::APP_NAME))
    }

    fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
        let (mut uid, mut gid) = (0, 0);
        // SAFETY: the descriptor is open as long as `stream` is borrowed, and both pointers are to live locals.
        match unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } {
            0 => Ok(uid),
            _ => Err(io::Error::last_os_error()),
        }
    }
}
