//! Remote folders (SFTP, FTP, FTPS) as virtual folders: their paths ([`url`]) and what filemar needs from a server
//! ([`RemoteFs`]). The protocols themselves live in the `filemar-remote` crate, which hands out one shared
//! connection per server ([`RemoteHub`]); copying, moving and deleting between local and remote folders runs on
//! the file operations' engine, which sees a server as a [`RemoteVfs`]. Paths on the server are absolute and
//! `/` separated (`RemotePath::path`).

mod address;
mod items;
mod port;
mod ssh_config;
mod vfs;

pub use crate::path::{Protocol, RemotePath, Server, is_remote};
pub use address::{Scheme, ServerAddress};
pub use items::{NewItem, create, rename};
use port::NEEDS_HOST;
pub use port::{RemoteFs, RemoteHub, RemoteMeta, RemoteWriter, bad_address, is_plain_name};
pub use ssh_config::{HostConfig, for_host as ssh_config_for_host};
pub use vfs::{FolderReads, RemoteVfs};
