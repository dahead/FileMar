//! Remote folders (SFTP, FTP, FTPS) as virtual folders: their addresses ([`ServerAddress`]) and what filemar needs
//! from a server ([`RemoteFs`]). The protocols themselves live in the `filemar-remote` crate, which hands out one
//! shared connection per server ([`RemoteHub`]) or says why it cannot ([`ConnectError`]); copying, moving and
//! deleting between local and remote folders runs on the file operations' engine, which sees a server as a
//! [`RemoteVfs`]. Paths on the server are [`ServerPath`]s.

mod address;
mod connect;
mod items;
mod network_source;
mod port;
mod secret;
mod share_server;
mod ssh_config;
mod vfs;

pub use crate::path::{Connector, HostName, Protocol, RemotePath, Scheme, Server, ServerPath, ServerScheme, UserName};
pub use address::{AddressError, ConnectTarget, ServerAddress};
pub use connect::{ConnectError, ConnectProblem, HostKeyFingerprint, PasswordAttempt};
pub use items::{create, rename};
pub use network_source::NetworkSource;
pub use port::{RemoteFs, RemoteHub, RemoteMeta, RemoteWriter, bad_address, replace_by_renames};
pub use secret::Secret;
pub use share_server::{ShareName, ShareServer};
pub use ssh_config::{HostConfig, for_host as ssh_config_for_host};
pub use vfs::RemoteVfs;
