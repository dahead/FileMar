//! Where the files of a network drive or mount come from, as the system reports it: a drive letter mapped to a
//! share (Windows), a network file system's mount source, a share's address (macOS), or a share GVfs mounted (Linux). Shown in
//! tooltips and lists; [`ServerAddress::is_mounted_as`] tells a remembered server is connected.

use super::ServerAddress;
use crate::path::{DriveLetter, HostName, LocalPath, UncPath};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkSource {
    /// A drive letter mapped to an SMB or WebDAV share (`S:` → `\\server\share`); it may be remembered without a
    /// connection.
    Drive { letter: DriveLetter, share: UncPath },
    /// A network file system's mount source in the system's own words (`server:/export`, `//server/share`,
    /// `user@host:`): shown, never read again.
    Mount(String),
    /// A share whose address the system names with the mount (macOS).
    Address(ServerAddress),
    /// A share GVfs mounted: its protocol as GVfs names it (`smb`, `dav`, `sftp`, `afp`) and its server.
    Gvfs { scheme: Box<str>, host: Option<HostName> },
}

impl NetworkSource {
    /// What to look at to tell whether the source answers while it is not connected (a remembered drive's share);
    /// `None` when nothing but the mount itself can tell.
    pub fn probe_path(&self) -> Option<LocalPath> {
        match self {
            NetworkSource::Drive { share, .. } => Some(share.local_path()),
            NetworkSource::Mount(_) | NetworkSource::Address(_) | NetworkSource::Gvfs { .. } => None,
        }
    }
}

/// `\\server\share`, the mount source, or `smb://server`.
impl fmt::Display for NetworkSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetworkSource::Drive { share, .. } => share.fmt(f),
            NetworkSource::Mount(source) => f.write_str(source),
            NetworkSource::Address(address) => address.fmt(f),
            NetworkSource::Gvfs { scheme, host } => {
                write!(f, "{scheme}://")?;
                host.as_ref().map_or(Ok(()), |h| h.fmt(f))
            }
        }
    }
}

impl ServerAddress {
    /// The system connected this address and lists it as `source`: GVfs as a mount of its scheme and server, Windows
    /// as a drive mapped to the UNC path it connects (letters compared without case), macOS by the share's address.
    pub fn is_mounted_as(&self, source: &NetworkSource) -> bool {
        match source {
            NetworkSource::Gvfs { scheme, host } => {
                **scheme == *self.server.scheme.name() && host.as_ref() == Some(&self.server.host)
            }
            NetworkSource::Drive { share, .. } => self.unc().is_some_and(|unc| unc.same(share)),
            NetworkSource::Address(mounted) => self.lies_in(mounted),
            NetworkSource::Mount(_) => false,
        }
    }

    /// The address is the folder `mounted` or one below it, whoever is logged in (letters compared without case, as
    /// SMB servers do).
    fn lies_in(&self, mounted: &ServerAddress) -> bool {
        let (here, there) = (&self.server, &mounted.server);
        let mut parts = self.path.parts();
        (here.scheme, &here.host, here.port) == (there.scheme, &there.host, there.port)
            && mounted.path.parts().all(|folder| parts.next().is_some_and(|part| part.eq_ignore_ascii_case(folder)))
    }
}
