//! Linux' part of the local sockets: they lie in `$XDG_RUNTIME_DIR/filemar`, else in `/tmp/filemar-<uid>`. Abstract
//! sockets are not used, as they have no owner: every local user could connect to them or take a name first.

use crate::unix::local_socket::SocketRules;
use rustix::net::sockopt::socket_peercred;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

pub(crate) struct LinuxSockets;

impl SocketRules for LinuxSockets {
    const MAX_PATH: usize = 107;

    fn folder(uid: u32) -> PathBuf {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|dir| dir.is_absolute());
        match runtime {
            Some(runtime) => runtime.join(filemar_core::APP_NAME),
            None => std::env::temp_dir().join(format!("{}-{uid}", filemar_core::APP_NAME)),
        }
    }

    fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
        Ok(socket_peercred(stream)?.uid.as_raw())
    }
}
