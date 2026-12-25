use crate::common::unsupported;
use crate::types::{ConnectRequest, Credentials, Duplex, Interaction, NetworkSource};
use filemar_fs::listing::ItemMeta;
use filemar_fs::path::{DriveLetter, LocalPath, ServerName};
use filemar_fs::server::{ShareName, ShareServer};
use std::ffi::OsStr;
use std::io;
use std::path::Path;

/// Network drives and server connections ([`crate::Platform::network`]).
pub trait Network: Send + Sync {
    /// Connects a remembered network drive to its `source` again; fails for a source that cannot be connected so
    /// (a mount).
    fn reconnect_network(&self, source: &NetworkSource, interaction: Interaction) -> io::Result<()>;
    /// Disconnects a network drive or unmounts a network mount (blocking: workers only).
    fn disconnect_network(&self, path: &Path) -> io::Result<()>;
    /// Connects the server share of `request` and returns the folder it appears in. Blocking: workers only.
    fn connect_server(&self, request: &ConnectRequest) -> io::Result<LocalPath>;
    /// The disk shares of `server` (its share list) as folders named by the share; fails where the system lists no
    /// shares. Blocking: workers only.
    fn shares(&self, _server: &ServerName, _visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()> {
        Err(unsupported())
    }
    /// Listing a server's shares, to choose one to connect; `None` where the system cannot.
    fn share_lists(&self) -> Option<&dyn ShareLists> {
        None
    }
    /// The protocols [`Network::connect_server`] connects here (SMB and WebDAV everywhere).
    fn server_schemes(&self) -> &'static [filemar_fs::server::Scheme];
    /// A connection to the user's SSH agent (Linux `SSH_AUTH_SOCK`, Windows the OpenSSH agent's pipe);
    /// `NotFound` when none runs. The agent answers each request before the next one is sent. Blocking.
    fn ssh_agent(&self) -> io::Result<Box<dyn Duplex>> {
        Err(unsupported())
    }
    /// Drive letters free for a new connection; `None` where the system has no drive letters.
    fn free_drive_letters(&self) -> Option<Vec<DriveLetter>>;
    /// Calls `changed` (from a thread of its own) whenever the network changes – an address or a link came or
    /// went – so network locations can be checked again at once. Call once per process.
    fn watch_network(&self, changed: Box<dyn Fn() + Send>);
}

/// The disk shares of SMB servers ([`Network::share_lists`]).
pub trait ShareLists: Send + Sync {
    /// The names of `server`'s disk shares as `credentials` may see them, hidden ones included. Blocking: workers only.
    fn share_names(&self, server: &ShareServer, credentials: &Credentials) -> io::Result<Vec<ShareName>>;
}
