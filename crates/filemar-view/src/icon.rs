//! An icon as the views paint it ([`Icon`]), and where an item lies, borrowed from its list ([`ItemAt`],
//! [`LocalItem`]): the icon cache's key is hashed from the pieces, and the item's path is built only when its icon or
//! thumbnail is not cached yet and has to be asked for. A thumbnail's key also holds what the file was like
//! ([`ThumbStamp`]). The subfolders of a folder that are places with an icon of their own ([`PlacesIn`]). How the
//! icons of a list that shows other items come into view ([`IconReveal`]): those that arrive ([`Arrival`]) are
//! held back briefly and fade in together, later ones each on their own.

use filemar_fs::listing::{FileItem, ItemMeta};
use filemar_fs::path::{LocalPath, PathCase};
use filemar_fs::time::Timestamp;
use filemar_platform::PlaceIcon;
use filemar_ui_base::anim::Anim;
use filemar_ui_base::theme::metrics;
use gpui::RenderImage;
use std::ffi::{OsStr, OsString};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

filemar_fs::serial_type!(
    /// The icon cache's requests for the items of one folder a list shows: dropped when the list shows other items,
    /// so the cache does not make icons nobody sees any more.
    pub IconGeneration
);

/// The subfolders of one folder that are places with an icon of their own (the home folder's Documents, a mount
/// point), by name. Usually empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlacesIn(Vec<(OsString, PlaceIcon)>);

impl PlacesIn {
    pub fn new(places: Vec<(OsString, PlaceIcon)>) -> PlacesIn {
        PlacesIn(places)
    }

    /// The icon of the subfolder `name`, with names compared as `case` says.
    pub fn icon_of(&self, name: &OsStr, case: PathCase) -> Option<PlaceIcon> {
        self.0.iter().find(|(n, _)| case.os_eq(n, name)).map(|(_, icon)| *icon)
    }
}

/// An image of the icon cache.
#[derive(Clone)]
pub struct Icon {
    pub image: Arc<RenderImage>,
    /// Size in pixels.
    pub width: u32,
    pub height: u32,
    /// When the cache got it.
    pub arrived: Arrival,
}

/// When an image came into the icon cache: a time of the animation clock (seconds since the process start).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Arrival(f64);

impl Arrival {
    /// An arrival at the animation clock's time `now`.
    pub fn at(now: f64) -> Arrival {
        Arrival(now)
    }
}

/// How the icons of the items a list shows come into view once it shows other items. Icons the cache already had
/// are there at once. Those that arrive afterwards are held back until the icons in view are all there, at most
/// [`metrics::ICON_GATHER`], and then fade in together; one that arrives later still fades in when it arrives. The
/// drawn fallback of an icon that is not there stays away while the list gathers and fades in with the others.
/// Times are those of the animation clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum IconReveal {
    /// No icon of these items was painted yet.
    #[default]
    Unshown,
    /// Icons that arrive after `since` are held back.
    Gathering { since: f64 },
    /// The icons held back since `since` fade in from `at`, later ones from their arrival.
    Revealed { since: f64, at: f64 },
}

impl IconReveal {
    /// The state after a paint at `now`. `drew`: it painted icons of these items; `missed`: one of them was not
    /// ready.
    #[must_use]
    pub fn painted(self, drew: bool, missed: bool, now: f64) -> IconReveal {
        match self {
            IconReveal::Unshown if !drew => IconReveal::Unshown,
            IconReveal::Unshown if missed => IconReveal::Gathering { since: now },
            IconReveal::Unshown => IconReveal::Revealed { since: now, at: now },
            IconReveal::Gathering { since } if !missed || now - since >= metrics::ICON_GATHER.as_secs_f64() => {
                IconReveal::Revealed { since, at: now }
            }
            IconReveal::Gathering { .. } | IconReveal::Revealed { .. } => self,
        }
    }

    /// Whether the state changes or icons fade at `now` without anything arriving, so the list has to paint again.
    pub fn in_motion(self, now: f64) -> bool {
        match self {
            IconReveal::Unshown => false,
            IconReveal::Gathering { .. } => true,
            IconReveal::Revealed { at, .. } => Self::faded_in(at, now) < 1.0,
        }
    }

    /// How visible (0…1) an image that arrived at `arrived` is at `time`.
    pub fn image(self, arrived: Arrival, time: f64) -> f32 {
        match self {
            IconReveal::Unshown => 1.0,
            IconReveal::Gathering { since } | IconReveal::Revealed { since, .. } if arrived.0 <= since => 1.0,
            IconReveal::Gathering { .. } => 0.0,
            IconReveal::Revealed { at, .. } => Self::faded_in(at.max(arrived.0), time),
        }
    }

    /// How visible (0…1) the drawn fallback of an icon that is not there is at `time`.
    pub fn fallback(self, time: f64) -> f32 {
        match self {
            IconReveal::Unshown | IconReveal::Gathering { .. } => 0.0,
            IconReveal::Revealed { at, .. } => Self::faded_in(at, time),
        }
    }

    /// When an image that arrived at `arrived` began to come into view, for what it replaced; `now` for one that
    /// is held back or did not have to come in.
    pub fn shown_from(self, arrived: Arrival, now: f64) -> f64 {
        match self {
            IconReveal::Revealed { since, at } if arrived.0 > since => at.max(arrived.0).min(now),
            IconReveal::Unshown | IconReveal::Gathering { .. } | IconReveal::Revealed { .. } => now,
        }
    }

    /// The share (0…1) of a fade that began at `start` done at `time`.
    fn faded_in(start: f64, time: f64) -> f32 {
        let mut fade = Anim::new(0.0);
        let duration = metrics::ICON_FADE.as_secs_f32();
        fade.set(1.0, start, duration);
        fade.get(time, duration)
    }
}

/// What a thumbnail is made from: the file's last write time and size, so a file that changed gets a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThumbStamp {
    modified: Option<Timestamp>,
    size: u64,
}

impl ThumbStamp {
    pub fn of(item: &FileItem) -> ThumbStamp {
        ThumbStamp { modified: item.modified, size: item.size }
    }

    /// The stamp of an item that gets a thumbnail where thumbnails are shown: a file whose content is here; `None`
    /// for a folder and for a file that lies only in the cloud (reading it would download it).
    pub fn for_thumbnail(item: &FileItem) -> Option<ThumbStamp> {
        item.is_readable_file().then(|| ThumbStamp::of(item))
    }

    /// The same for an item read by its path, without a list.
    pub fn for_thumbnail_of(meta: &ItemMeta) -> Option<ThumbStamp> {
        meta.is_readable_file().then_some(ThumbStamp { modified: meta.modified, size: meta.size })
    }
}

#[derive(Clone, Copy)]
pub enum ItemAt<'a> {
    /// `name` in `folder`.
    In(&'a Path, &'a OsStr),
    /// `name` in the folder `dir` below `root` (a search hit; `dir` is relative to `root`, empty for `root` itself).
    Below(&'a Path, &'a Path, &'a OsStr),
}

impl<'a> ItemAt<'a> {
    /// An item known by its full path (the trash, tag and compare views): the same key as in its folder's view.
    pub fn of(path: &'a Path) -> Self {
        match (path.parent(), path.file_name()) {
            (Some(folder), Some(name)) => ItemAt::In(folder, name),
            // A root has no name: an empty folder joined with it gives it back.
            _ => ItemAt::In(Path::new(""), path.as_os_str()),
        }
    }

    /// The item's path (one allocation of the right size).
    pub fn path(&self) -> PathBuf {
        match *self {
            ItemAt::In(folder, name) => folder.join(name),
            ItemAt::Below(root, dir, name) => {
                let mut path = PathBuf::with_capacity(root.as_os_str().len() + dir.as_os_str().len() + name.len() + 2);
                path.push(root);
                if !dir.as_os_str().is_empty() {
                    path.push(dir);
                }
                path.push(name);
                path
            }
        }
    }
}

/// The folder's components, then the name: a search hit (`Below(root, dir, name)`: the components of `root`, then
/// those of `dir`) has the key of the same file in its folder's view (`In(root/dir, name)`) without the joined path.
impl Hash for ItemAt<'_> {
    fn hash<H: Hasher>(&self, h: &mut H) {
        let (folder, dir, name) = match *self {
            ItemAt::In(folder, name) => (folder, Path::new(""), name),
            ItemAt::Below(root, dir, name) => (root, dir, name),
        };
        for c in folder.components().chain(dir.components()) {
            c.as_os_str().hash(h);
        }
        name.hash(h);
    }
}

/// An item on this computer, whose own icon or thumbnail the system can read: where it lies, borrowed from a local
/// folder (or the item's own path) of its list.
#[derive(Clone, Copy)]
pub enum LocalItem<'a> {
    /// The item's own path (the trash, tag and compare views).
    At(&'a LocalPath),
    /// `name` in `folder`.
    In(&'a LocalPath, &'a OsStr),
    /// `name` in the folder `dir` below `root` (a search hit; `dir` is relative to `root`, empty for `root` itself).
    Below(&'a LocalPath, &'a Path, &'a OsStr),
}

impl<'a> LocalItem<'a> {
    /// Where the item lies, for the cache key: the same key as the item's [`ItemAt`] in its list.
    pub fn at(self) -> ItemAt<'a> {
        match self {
            LocalItem::At(path) => ItemAt::of(path),
            LocalItem::In(folder, name) => ItemAt::In(folder, name),
            LocalItem::Below(root, dir, name) => ItemAt::Below(root, dir, name),
        }
    }

    /// The item's path.
    pub fn path(self) -> LocalPath {
        match self {
            LocalItem::At(path) => path.clone(),
            LocalItem::In(folder, name) => folder.join(name),
            LocalItem::Below(root, dir, name) if dir.as_os_str().is_empty() => root.join(name),
            LocalItem::Below(root, dir, name) => root.join(dir.join(name)),
        }
    }
}
