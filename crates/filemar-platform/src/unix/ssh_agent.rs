//! The user's SSH agent, at the socket `$SSH_AUTH_SOCK` names.

use std::io;
use std::os::unix::net::UnixStream;

pub(crate) fn connect() -> io::Result<UnixStream> {
    let socket = std::env::var_os("SSH_AUTH_SOCK")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| io::Error::from(crate::PlatformError::NoSshAgent))?;
    UnixStream::connect(socket)
}
