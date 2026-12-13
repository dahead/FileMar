//! The text form of a place, written and read where a place leaves or enters filemar's types (the session, the
//! address bar, messages between processes). A local folder is its path; a folder inside an archive is the archive
//! file's path with the inner path below it (`backup.zip/docs`); a server folder is its address
//! (`sftp://user@host/path`); the virtual places have texts of their own: `::ThisPC`, `::Trash`, `::Jobs`, `\\server`
//! (a share list), `::Tag:Red`, `::Search:<id>` (a saved search by its id, so the text stays when it is renamed) and
//! `::Compare:12` (a comparison by its job's number, which lives only while the app runs).

use super::remote_url::names_server;
use super::value::{ArchiveLocation, SearchView};
use super::{ArchivePath, FolderFormat, LocalPath, Place, PlaceRules, RemotePath, Rules, ServerName};
use crate::tags::{TagName, TagNameError};
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

const THIS_PC: &str = "::ThisPC";
const TRASH: &str = "::Trash";
const JOBS: &str = "::Jobs";
const TAG_PREFIX: &str = "::Tag:";
const SEARCH_PREFIX: &str = "::Search:";
/// Between a saved search's id and the folder shown where it was opened (`::Search:<id>@/home/me`).
const SEARCH_SHOWN: char = '@';
const COMPARE_PREFIX: &str = "::Compare:";

/// Why a text names no place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceError {
    Empty,
    /// A server's scheme (`sftp://`) without a valid server address.
    Server,
    /// `::Tag:` with a name no tag can have.
    Tag(TagNameError),
    /// `::Search:` without a saved search's id (also a search written by its name, as before ids).
    SavedSearch,
    /// `::Compare:` without a job's number.
    Compare,
}

impl fmt::Display for PlaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PlaceError::Empty => "no place given",
            PlaceError::Server => "not a valid server address",
            PlaceError::Tag(_) => "not a valid tag name",
            PlaceError::SavedSearch => "not a saved search's id",
            PlaceError::Compare => "not a comparison's number",
        })
    }
}

impl std::error::Error for PlaceError {}

impl Place {
    /// The place `path` names, archives told from real folders and share lists by `rules`. No I/O.
    pub fn from_path(path: &Path, rules: &dyn PlaceRules) -> Result<Place, PlaceError> {
        if path.as_os_str().is_empty() {
            return Err(PlaceError::Empty);
        }
        if let Some(text) = path.to_str() {
            if let Some(place) = virtual_place(text)? {
                return Ok(place);
            }
            if names_server(text) {
                return RemotePath::parse_str(text).map(Place::Remote).ok_or(PlaceError::Server);
            }
            if let Some(server) = share_list(text, rules.slash_share_lists()) {
                return Ok(Place::Shares(server));
            }
        }
        Ok(match archive_of(path, rules) {
            Some(at) => Place::Archive(at),
            None => Place::Folder(LocalPath::parsed(path.to_path_buf())),
        })
    }

    /// The text form as a path (a local folder's path exactly, also when it is no UTF-8).
    pub fn to_path(&self) -> PathBuf {
        match self {
            Place::Folder(path) => path.to_path_buf(),
            Place::Archive(at) => {
                let mut path = at.file.to_path_buf();
                path.extend(at.inner.parts());
                path
            }
            _ => PathBuf::from(self.to_string()),
        }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Place::Folder(path) => write!(f, "{}", path.display()),
            Place::Archive(_) => write!(f, "{}", self.to_path().display()),
            Place::Remote(at) => write!(f, "{at}"),
            Place::ThisPc => f.write_str(THIS_PC),
            Place::Trash => f.write_str(TRASH),
            Place::Jobs => f.write_str(JOBS),
            Place::Shares(server) => write!(f, r"\\{server}"),
            Place::Tag(tag) => write!(f, "{TAG_PREFIX}{tag}"),
            Place::SavedSearch(SearchView { id, shown: None }) => write!(f, "{SEARCH_PREFIX}{id}"),
            Place::SavedSearch(SearchView { id, shown: Some(shown) }) => {
                write!(f, "{SEARCH_PREFIX}{id}{SEARCH_SHOWN}{}", shown.display())
            }
            Place::Compare(id) => write!(f, "{COMPARE_PREFIX}{id}"),
        }
    }
}

impl FromStr for Place {
    type Err = PlaceError;

    /// The place a text names as [`Place::from_path`] reads it, with every name like an archive taken as an archive
    /// and only `\\server` as a share list (the form `Display` writes).
    fn from_str(text: &str) -> Result<Place, PlaceError> {
        Place::from_path(Path::new(text), &Rules { slash_share_lists: false })
    }
}

/// The stored form: the text form ([`Place`]'s `Display`), read back with `FromStr`.
impl serde::Serialize for Place {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Place {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Place, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

/// The virtual place `text` names by its own text; `None` for any other text.
fn virtual_place(text: &str) -> Result<Option<Place>, PlaceError> {
    let place = match text {
        THIS_PC => Place::ThisPc,
        TRASH => Place::Trash,
        JOBS => Place::Jobs,
        _ if let Some(name) = text.strip_prefix(TAG_PREFIX) => {
            Place::Tag(TagName::parse(name).map_err(PlaceError::Tag)?.into())
        }
        _ if let Some(rest) = text.strip_prefix(SEARCH_PREFIX) => {
            let (id, shown) = match rest.split_once(SEARCH_SHOWN) {
                Some((id, shown)) => (id, Some(LocalPath::stored(shown.to_owned()))),
                None => (rest, None),
            };
            Place::SavedSearch(SearchView { id: id.parse().map_err(|_| PlaceError::SavedSearch)?, shown })
        }
        _ if let Some(id) = text.strip_prefix(COMPARE_PREFIX) => {
            Place::Compare(id.parse().map_err(|_| PlaceError::Compare)?)
        }
        _ => return Ok(None),
    };
    Ok(Some(place))
}

/// The server of a share list's text (`\\server` or `\\server\`; with `slash` also `//server`).
fn share_list(text: &str, slash: bool) -> Option<ServerName> {
    let rest = text.strip_prefix(r"\\").or_else(|| text.strip_prefix("//").filter(|_| slash))?;
    ServerName::new(rest.trim_end_matches(['\\', '/']))
}

/// The folder inside an archive `path` names: the archive is the outermost component named like one that is not
/// known to be a real folder ([`PlaceRules`]). Only the folder reader finds out on the disk (it may learn that
/// `backup.zip` is a real folder; the text is read again then).
pub(super) fn archive_of(path: &Path, rules: &dyn PlaceRules) -> Option<ArchiveLocation> {
    if !archive_named(path) {
        return None;
    }
    let mut file = PathBuf::with_capacity(path.as_os_str().len());
    let mut components = path.components();
    for c in components.by_ref() {
        file.push(c);
        if let Some(format) = format(c)
            && !rules.is_real_folder(&file)
        {
            let inner = ArchivePath::normalized(&components.as_path().to_string_lossy());
            return Some(ArchiveLocation { file: LocalPath::parsed(file), format, inner });
        }
    }
    None
}

/// The browsable archive format a path component's name has.
fn format(c: Component) -> Option<FolderFormat> {
    c.as_os_str().to_str().and_then(FolderFormat::from_name)
}

/// Whether a part of `path` is named like an archive that opens as a folder.
pub(super) fn archive_named(path: &Path) -> bool {
    path.components().any(|c| format(c).is_some())
}
