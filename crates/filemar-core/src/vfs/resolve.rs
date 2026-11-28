//! Which file system a path of an operation is on: a server path's server (connected once per operation through
//! the hub), else this computer.

use super::{LocalFs, Vfs};
use crate::place::ItemPath;
use crate::remote::vfs::RemoteVfs;
use crate::remote::{RemoteHub, Server};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

/// The file systems of one operation.
pub struct Sides {
    local: Arc<LocalFs>,
    hub: Option<&'static dyn RemoteHub>,
    servers: Vec<(Server, Arc<RemoteVfs>)>,
    /// The servers keep each listing for a second read (an operation that counts first).
    memo: bool,
}

impl Sides {
    /// `hub`: `None` where servers cannot be reached (their paths then fail).
    pub fn new(local: Arc<LocalFs>, hub: Option<&'static dyn RemoteHub>, memo: bool) -> Sides {
        Sides { local, hub, servers: Vec::new(), memo }
    }

    pub fn local(&self) -> &Arc<LocalFs> {
        &self.local
    }

    /// The file system of `path` and the path as that file system reads it (a server path normalized).
    pub fn resolve(&mut self, path: &ItemPath) -> io::Result<(Arc<dyn Vfs>, PathBuf)> {
        let remote = match path {
            ItemPath::Local(path) => return Ok((self.local.clone(), path.to_path_buf())),
            ItemPath::Remote(remote) => remote,
        };
        let normalized = remote.to_path();
        if let Some((_, fs)) = self.servers.iter().find(|(s, _)| *s == remote.server) {
            return Ok((fs.clone(), normalized));
        }
        let not_here = || io::Error::new(io::ErrorKind::Unsupported, crate::i18n::t("common.not_on_this_computer"));
        let hub = self.hub.ok_or_else(not_here)?;
        let fs = Arc::new(RemoteVfs::new(hub.connect(&remote.server)?, &remote.server, self.memo));
        self.servers.push((remote.server.clone(), fs.clone()));
        Ok((fs, normalized))
    }
}
