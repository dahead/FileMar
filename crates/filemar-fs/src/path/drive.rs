//! The two roots a Windows path can start with: a drive letter (`S:`) and a share by UNC path (`\\server\share`).
//! Plain values the Windows adapter and its callers pass instead of path text; reading one from a path happens
//! once, in [`DriveLetter::of`] and [`UncPath::of`].

use super::{LocalPath, ServerName};
use std::fmt;
use std::path::Path;

/// A drive letter, `A` to `Z` (kept in upper case).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DriveLetter(u8);

impl DriveLetter {
    /// The letters a new connection may take, `D` to `Z` (A and B are the floppy drives', C the system's).
    pub fn for_connections() -> impl Iterator<Item = DriveLetter> {
        (b'D'..=b'Z').map(DriveLetter)
    }

    /// Every letter, `A` to `Z`.
    pub fn all() -> impl Iterator<Item = DriveLetter> {
        (b'A'..=b'Z').map(DriveLetter)
    }

    /// `None` for a character that is no ASCII letter.
    pub fn new(letter: char) -> Option<DriveLetter> {
        letter.is_ascii_alphabetic().then(|| DriveLetter(letter.to_ascii_uppercase() as u8))
    }

    /// The drive a path like `S:\folder` (or the device name `S:`) lies on; `None` for any other path.
    pub fn of(path: &Path) -> Option<DriveLetter> {
        let text = path.to_str()?;
        let mut chars = text.chars();
        let (letter, colon) = (chars.next()?, chars.next()?);
        (colon == ':').then_some(())?;
        DriveLetter::new(letter)
    }

    pub fn as_char(self) -> char {
        char::from(self.0)
    }

    /// Its bit in a mask of drives (bit 0 = `A`), as the system reports the drives in use.
    pub fn bit(self) -> u32 {
        1 << (self.0 - b'A')
    }

    /// The device name the system takes for the drive: `S:`.
    pub fn device(self) -> String {
        format!("{}:", self.as_char())
    }

    /// The drive's root folder, `S:\`.
    pub fn root(self) -> LocalPath {
        LocalPath::from_system(format!("{}:\\", self.as_char()))
    }
}

/// Written as the device name, `S:`.
impl fmt::Display for DriveLetter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.as_char())
    }
}

/// A share on a server and a folder in it, as Windows names it: `\\server\share\folder`. The server part may carry
/// WebDAV's port and protocol marks (`host@SSL@8443`); the share is never empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UncPath {
    server: ServerName,
    share: Box<str>,
    /// The folders below the share, separated by `\`; empty for the share itself.
    rest: Box<str>,
}

impl UncPath {
    /// `None` when `server` is no server name or `share` is empty or holds a separator. `rest` lists the folders
    /// below the share.
    pub fn new<'a>(server: ServerName, share: &str, rest: impl IntoIterator<Item = &'a str>) -> Option<UncPath> {
        let valid = |part: &str| !part.is_empty() && !part.contains(['\\', '/']);
        if !valid(share) {
            return None;
        }
        let rest: Vec<&str> = rest.into_iter().collect();
        rest.iter().all(|p| valid(p)).then(|| UncPath { server, share: share.into(), rest: rest.join("\\").into() })
    }

    /// The share a path like `\\server\share\folder` lies in, with the folders below it; `None` for any other path
    /// (a drive path, a server without a share, a device or verbatim path `\\?\…`).
    pub fn parse(text: &str) -> Option<UncPath> {
        let mut parts = text.strip_prefix(r"\\")?.split('\\').filter(|p| !p.is_empty());
        let server = ServerName::new(parts.next()?)?;
        let share = parts.next()?;
        UncPath::new(server, share, parts)
    }

    /// [`UncPath::parse`] of a path's text.
    pub fn of(path: &Path) -> Option<UncPath> {
        UncPath::parse(path.to_str()?)
    }

    pub fn server(&self) -> &ServerName {
        &self.server
    }

    pub fn share(&self) -> &str {
        &self.share
    }

    /// The same share and folder, whatever the case of the letters (Windows compares them so).
    pub fn same(&self, other: &UncPath) -> bool {
        self.to_string().to_lowercase() == other.to_string().to_lowercase()
    }

    /// The path as a folder of this computer's file system (a share is opened like a local folder).
    pub fn local_path(&self) -> LocalPath {
        LocalPath::from_system(self.to_string())
    }
}

impl fmt::Display for UncPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, r"\\{}\{}", self.server, self.share)?;
        if !self.rest.is_empty() {
            write!(f, r"\{}", self.rest)?;
        }
        Ok(())
    }
}
