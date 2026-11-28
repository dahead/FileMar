//! The place a list or tab shows (not a favorite: those are [`crate::places`]): its path as text, as it travels
//! through filemar (tabs, history, session, address bar), and its kind, parsed once from that text. Code asks the
//! kind what it may do with the place instead of looking at the text. The text stays exactly as it came (a
//! server's subfolder joined on Windows keeps its `\`), so [`Place::path`] gives back what was parsed.

mod archive_name;
mod item;
mod kind;
mod local;
mod remote_url;
mod text;

pub use archive_name::ArchiveFormat;
pub use item::ItemPath;
pub use kind::PlaceKind;
pub use local::LocalPath;
pub use remote_url::{Protocol, RemotePath, Server, is_remote};

use std::path::{Path, PathBuf};

/// What reading a place's kind needs to know beyond its text, which core does not find out itself (no I/O, no
/// platform code): the folders named like an archive that are real folders, and how the system writes share lists.
pub trait PlaceRules {
    /// The folder named like an archive (`backup.zip/`) was found to be a real folder by a folder reader (the app
    /// keeps what its readers learned).
    fn is_real_folder(&self, _path: &Path) -> bool {
        false
    }

    /// `//server` names a server's share list as `\\server` does (Windows); elsewhere it is a folder (`//usr` is
    /// `/usr`).
    fn slash_share_lists(&self) -> bool;
}

/// The rules without learned folders: every name like an archive is taken as an archive.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub slash_share_lists: bool,
}

impl PlaceRules for Rules {
    fn slash_share_lists(&self) -> bool {
        self.slash_share_lists
    }
}

/// A place: its text and its kind, always in step (the fields are only set together, by [`Place::parse`] or the
/// constructors).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    path: Text,
    kind: PlaceKind,
}

/// A place's text: a local folder's kept as the [`LocalPath`] it is, so [`Place::local_folder`] lends it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Text {
    Local(LocalPath),
    Other(PathBuf),
}

impl Text {
    fn new(path: PathBuf, kind: &PlaceKind) -> Text {
        match kind {
            PlaceKind::Local => Text::Local(LocalPath::parsed(path)),
            _ => Text::Other(path),
        }
    }

    fn path(&self) -> &Path {
        match self {
            Text::Local(path) => path,
            Text::Other(path) => path,
        }
    }

    fn into_path(self) -> PathBuf {
        match self {
            Text::Local(path) => path.into_path_buf(),
            Text::Other(path) => path,
        }
    }
}

impl Default for Place {
    /// No place yet (an empty path, a list before its first folder).
    fn default() -> Self {
        Place { path: Text::Local(LocalPath::default()), kind: PlaceKind::Local }
    }
}

impl AsRef<Path> for Place {
    fn as_ref(&self) -> &Path {
        self.path.path()
    }
}

impl Place {
    /// The place `path` names. No I/O.
    pub fn parse(path: impl Into<PathBuf>, rules: &dyn PlaceRules) -> Place {
        let path = path.into();
        let kind = PlaceKind::of(&path, rules);
        Place { path: Text::new(path, &kind), kind }
    }

    /// The same text parsed again: an archive's kind may have changed since `rules` learned more folders.
    pub fn reparse(self, rules: &dyn PlaceRules) -> Place {
        Place::parse(self.path.into_path(), rules)
    }

    pub fn this_pc() -> Place {
        made(PathBuf::from(text::THIS_PC), PlaceKind::ThisPc)
    }

    pub fn trash() -> Place {
        made(PathBuf::from(text::TRASH), PlaceKind::Trash)
    }

    pub fn jobs() -> Place {
        made(PathBuf::from(text::JOBS), PlaceKind::Jobs)
    }

    /// The items carrying the tag `name` (not empty).
    pub fn tag(name: &str) -> Place {
        made(text::tag_path(name), PlaceKind::Tag)
    }

    /// The results of the saved search `name` (not empty).
    pub fn saved_search(name: &str) -> Place {
        made(text::search_path(name), PlaceKind::Search)
    }

    /// The result of compare job `id`.
    pub fn compare(id: u64) -> Place {
        made(text::compare_path(id), PlaceKind::Compare(id))
    }

    /// A folder on a server.
    pub fn remote(at: RemotePath) -> Place {
        made(at.to_path(), PlaceKind::Remote(at))
    }

    /// The text, exactly as parsed.
    pub fn path(&self) -> &Path {
        self.path.path()
    }

    pub fn into_path(self) -> PathBuf {
        self.path.into_path()
    }

    pub fn kind(&self) -> &PlaceKind {
        &self.kind
    }

    /// The folder on this computer (not empty) that the system can open and watch.
    pub fn local_folder(&self) -> Option<&LocalPath> {
        match &self.path {
            Text::Local(path) if !path.as_os_str().is_empty() => Some(path),
            _ => None,
        }
    }

    /// The folder a shell can change into for this place: a local folder itself, for a folder inside an archive the
    /// folder the archive lies in; `None` for every other place.
    pub fn shell_folder(&self) -> Option<LocalPath> {
        match (&self.path, &self.kind) {
            (Text::Local(path), _) => Some(path.clone()),
            (_, PlaceKind::Archive { archive }) => archive.parent().map(|p| LocalPath::parsed(p.to_path_buf())),
            _ => None,
        }
    }

    /// The tag a tag view shows.
    pub fn tag_name(&self) -> Option<&str> {
        (self.kind == PlaceKind::Tag).then(|| self.kind.name_in(self.path())).flatten()
    }

    /// The saved search a search view shows.
    pub fn search_name(&self) -> Option<&str> {
        (self.kind == PlaceKind::Search).then(|| self.kind.name_in(self.path())).flatten()
    }

    /// The folder "Up" leads to: the parent folder (on a server up to its root); from a share its server's share
    /// list; from a drive root or the file system root "This PC" (with `drives_in_this_pc`); none from a virtual
    /// folder.
    pub fn parent(&self, drives_in_this_pc: bool) -> Option<PathBuf> {
        parent(self.path(), &self.kind, drives_in_this_pc)
    }

    /// [`Self::parent`] of any path, without keeping it.
    pub fn parent_of(path: &Path, drives_in_this_pc: bool, rules: &dyn PlaceRules) -> Option<PathBuf> {
        parent(path, &PlaceKind::of(path, rules), drives_in_this_pc)
    }
}

fn parent(path: &Path, kind: &PlaceKind, drives_in_this_pc: bool) -> Option<PathBuf> {
    match kind {
        PlaceKind::Remote(at) => at.parent().map(|p| p.to_path()),
        PlaceKind::BadRemote => None,
        kind if kind.is_virtual() => None,
        _ => text::local_parent(path, drives_in_this_pc),
    }
}

/// A place made by a constructor: in debug builds, its text must parse back to its kind.
fn made(path: PathBuf, kind: PlaceKind) -> Place {
    // No constructor's text starts with `//`: the share list rule does not matter.
    let rules = Rules { slash_share_lists: false };
    debug_assert_eq!(PlaceKind::of(&path, &rules), kind, "{path:?} does not parse back to its kind");
    Place { path: Text::new(path, &kind), kind }
}
