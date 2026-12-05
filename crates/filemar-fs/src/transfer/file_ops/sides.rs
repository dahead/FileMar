//! Which file system a path of an operation is on: a server path's server (connected once per operation through
//! the hub), else this computer.

use super::totals::{Totals, totals};
use crate::control::Control;
use crate::path::{ItemPath, LocalPath, ServerPath};
use crate::server::{RemoteHub, RemoteVfs};
use crate::vfs::{FolderReads, LocalFs};
use std::io;
use std::sync::Arc;

/// A path of an operation on its file system.
pub(crate) enum Side {
    Local(LocalPath),
    Server(Arc<RemoteVfs>, ServerPath),
}

/// The file systems of one operation.
pub(crate) struct Sides {
    local: LocalFs,
    hub: Option<&'static dyn RemoteHub>,
    servers: Vec<Arc<RemoteVfs>>,
    reads: FolderReads,
}

impl Sides {
    /// `hub`: `None` where servers cannot be reached (their paths then fail).
    pub(crate) fn new(local: LocalFs, hub: Option<&'static dyn RemoteHub>, reads: FolderReads) -> Sides {
        Sides { local, hub, servers: Vec::new(), reads }
    }

    /// This computer's file system (one per operation).
    pub(crate) fn local(&self) -> &LocalFs {
        &self.local
    }

    /// The file system of `path`, connected on first use.
    pub(crate) fn resolve(&mut self, path: &ItemPath) -> io::Result<Side> {
        let remote = match path {
            ItemPath::Local(path) => return Ok(Side::Local(path.clone())),
            ItemPath::Remote(remote) => remote,
        };
        if let Some(fs) = self.servers.iter().find(|fs| *fs.server() == remote.server) {
            return Ok(Side::Server(fs.clone(), remote.path.clone()));
        }
        let not_here = || io::Error::new(io::ErrorKind::Unsupported, filemar_i18n::t("common.not_on_this_computer"));
        let hub = self.hub.ok_or_else(not_here)?;
        let fs = Arc::new(RemoteVfs::new(hub.connect(&remote.server)?, &remote.server, self.reads));
        self.servers.push(fs.clone());
        Ok(Side::Server(fs, remote.path.clone()))
    }

    /// The totals of `side` with everything below it; partial once `control` is cancelled.
    pub(crate) fn totals(&self, side: &Side, control: &Control) -> Totals {
        match side {
            Side::Local(path) => totals(&self.local, path, control),
            Side::Server(fs, path) => totals(&**fs, path, control),
        }
    }
}
