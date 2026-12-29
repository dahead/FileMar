//! An icon as the views paint it ([`Icon`]), and where an item lies, borrowed from its list ([`ItemAt`],
//! [`LocalItem`]): the icon cache's key is hashed from the pieces, and the item's path is built only when its icon or
//! thumbnail is not cached yet and has to be asked for. A thumbnail's key also holds what the file was like
//! ([`ThumbStamp`]). The subfolders of a folder that are places with an icon of their own ([`PlacesIn`]). How the
//! icons of a list that shows other items come into view ([`IconReveal`]): those that arrive ([`Arrival`]) are
//! held back briefly and fade in together, later ones in groups; [`Entrance`] says for one paint how visible
//! each is.

use filemar_fs::listing::{FileItem, ItemMeta};
use filemar_fs::path::{LocalPath, PathCase};
use filemar_fs::time::Timestamp;
use filemar_platform::PlaceIcon;
use filemar_ui_base::anim::Motion;
use filemar_ui_base::theme::metrics;
use gpui::RenderImage;
use std::ffi::{OsStr, OsString};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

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

/// When a thumbnail was asked for: a time of the animation clock (seconds since the process start).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Asked(f64);

impl Asked {
    /// Asked for at the animation clock's time `now`.
    pub fn at(now: f64) -> Asked {
        Asked(now)
    }

    fn after(self, delay: Duration) -> f64 {
        self.0 + delay.as_secs_f64()
    }
}

/// When an image came into the icon cache: a time of the animation clock (seconds since the process start).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival {
    came: f64,
    /// When a thumbnail was asked for, as its type's icon may have stood in for it since; other images have none.
    asked: Option<Asked>,
}

impl Arrival {
    /// An arrival at the animation clock's time `now`.
    pub fn at(now: f64) -> Arrival {
        Arrival { came: now, asked: None }
    }

    /// This arrival, of the thumbnail asked for at `asked`.
    pub fn of_thumbnail(self, asked: Asked) -> Arrival {
        Arrival { asked: Some(asked), ..self }
    }

    /// Whether it is a thumbnail asked for after `time` that came promptly ([`metrics::PROMPT_THUMBNAIL`]): one
    /// that was made before and only had to be read.
    fn was_prompt_since(self, time: f64) -> bool {
        self.asked.is_some_and(|asked| asked.0 > time && self.came <= asked.after(metrics::PROMPT_THUMBNAIL))
    }
}

/// What the icon cache has of a file's thumbnail.
#[derive(Clone, Default)]
pub enum Thumbnail {
    Here(Icon),
    /// It is being made.
    Coming(Asked),
    /// The answer that came is that there is none.
    Refused(Arrival),
    /// None was asked for.
    #[default]
    Unasked,
}

impl Thumbnail {
    pub fn into_icon(self) -> Option<Icon> {
        match self {
            Thumbnail::Here(icon) => Some(icon),
            Thumbnail::Coming(_) | Thumbnail::Refused(_) | Thumbnail::Unasked => None,
        }
    }

    pub fn is_here(&self) -> bool {
        matches!(self, Thumbnail::Here(_))
    }
}

/// Why the icons of a list come into view anew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Occasion {
    /// The list shows other items.
    #[default]
    OtherItems,
    /// Another view shows the same items, whose icons were on screen just before.
    OtherView,
}

impl Occasion {
    /// How long arriving icons are held back at most.
    fn hold(self) -> Duration {
        match self {
            Occasion::OtherItems => metrics::ICON_GATHER,
            Occasion::OtherView => metrics::VIEW_GATHER,
        }
    }

    /// How long after a thumbnail was asked for something stands in for it. Where the types' icons were on screen
    /// just before, they come back with the others.
    fn stand_in_delay(self) -> Duration {
        match self {
            Occasion::OtherItems => metrics::STAND_IN_DELAY,
            Occasion::OtherView => metrics::VIEW_GATHER,
        }
    }
}

/// How the icons of the items a list shows come into view once it shows other items. Icons the cache already had
/// are there at once. Those that arrive afterwards are held back until the icons in view are all there, for a limited
/// time, and then fade in together; those that arrive later fade in in groups ([`metrics::ICON_BEAT`]), except for a
/// thumbnail scrolled into view that comes promptly ([`metrics::PROMPT_THUMBNAIL`]), which is there at once. The drawn
/// fallback of an icon that is not there stays away while the list gathers and fades in with the others. What stands
/// in for a thumbnail waits longer ([`metrics::STAND_IN_DELAY`]), so it does not flash up before a picture that comes
/// soon. Times are those of the animation clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IconReveal {
    /// No icon of these items was painted yet.
    Unshown(Occasion),
    /// Icons that arrive after `since` are held back.
    Gathering { occasion: Occasion, since: f64 },
    /// The icons held back since `since` fade in from `at`, later ones from the beat after their arrival.
    Revealed { occasion: Occasion, since: f64, at: f64 },
}

impl Default for IconReveal {
    fn default() -> Self {
        IconReveal::Unshown(Occasion::default())
    }
}

impl IconReveal {
    /// The state after a paint at `now`, whose next paint is at `next` (`now` where that is not known yet): icons held
    /// back start to fade in there, as the first frame of a window may be shown long after it was painted. `drew`:
    /// the paint showed icons of these items; `missed`: one of them was not ready.
    #[must_use]
    pub fn painted(self, drew: bool, missed: bool, now: f64, next: f64) -> IconReveal {
        match self {
            IconReveal::Unshown(_) if !drew => self,
            IconReveal::Unshown(occasion) if missed => IconReveal::Gathering { occasion, since: now },
            IconReveal::Unshown(occasion) => IconReveal::Revealed { occasion, since: now, at: now },
            IconReveal::Gathering { occasion, since } if !missed || next - since >= occasion.hold().as_secs_f64() => {
                IconReveal::Revealed { occasion, since, at: next }
            }
            IconReveal::Gathering { .. } | IconReveal::Revealed { .. } => self,
        }
    }

    /// The state for the first paint of a list whose window holds back the icons that arrived after `since`:
    /// the list holds back the same ones, so an icon does not show in the list before it does beside it.
    #[must_use]
    pub fn along_with(self, since: Option<f64>) -> IconReveal {
        match (self, since) {
            (IconReveal::Unshown(occasion), Some(since)) => IconReveal::Gathering { occasion, since },
            (IconReveal::Unshown(_), None) | (IconReveal::Gathering { .. } | IconReveal::Revealed { .. }, _) => self,
        }
    }

    /// The time since when arriving icons are held back or fade in, while at `now` some still may.
    pub fn coming_since(self, now: f64) -> Option<f64> {
        match self {
            IconReveal::Gathering { since, .. } | IconReveal::Revealed { since, .. } if self.in_motion(now) => {
                Some(since)
            }
            IconReveal::Unshown(_) | IconReveal::Gathering { .. } | IconReveal::Revealed { .. } => None,
        }
    }

    /// Whether the state changes or icons fade at `now` without anything arriving, so what shows them has to paint
    /// again.
    fn in_motion(self, now: f64) -> bool {
        match self {
            IconReveal::Unshown(_) => false,
            IconReveal::Gathering { .. } => true,
            IconReveal::Revealed { at, .. } => Self::faded_in(at, now) < 1.0,
        }
    }

    /// How visible (0…1) an image that arrived at `arrived` is at `time`.
    fn image(self, arrived: Arrival, time: f64) -> f32 {
        match self {
            // Scrolled into view and read at once: there without a fade, like one the cache already had.
            IconReveal::Revealed { at, .. } if arrived.was_prompt_since(at) => 1.0,
            IconReveal::Unshown(_) | IconReveal::Gathering { .. } | IconReveal::Revealed { .. } => {
                self.shown_since(arrived.came, self.fade_start(arrived), time)
            }
        }
    }

    /// How visible (0…1) at `time` is what stands in for `missing`, which is not there.
    fn stand_in(self, missing: &Thumbnail, time: f64) -> f32 {
        match missing {
            Thumbnail::Coming(_) if matches!(self, IconReveal::Unshown(_)) => 0.0,
            Thumbnail::Coming(asked) => {
                let start = self.stand_in_from(*asked);
                self.shown_since(start, start, time)
            }
            Thumbnail::Refused(answer) => {
                let start = self.fade_start(*answer);
                let start = answer.asked.map_or(start, |asked| start.min(self.stand_in_from(asked)));
                self.shown_since(answer.came, start, time)
            }
            Thumbnail::Here(_) | Thumbnail::Unasked => match self {
                IconReveal::Unshown(_) | IconReveal::Gathering { .. } => 0.0,
                IconReveal::Revealed { at, .. } => Self::faded_in(at, time),
            },
        }
    }

    /// How visible (0…1) at `time` is what there is since `event` and fades in from `start`.
    fn shown_since(self, event: f64, start: f64, time: f64) -> f32 {
        match self {
            IconReveal::Unshown(_) => 1.0,
            IconReveal::Gathering { since, .. } | IconReveal::Revealed { since, .. } if event <= since => 1.0,
            IconReveal::Gathering { .. } => 0.0,
            IconReveal::Revealed { at, .. } => Self::faded_in(at.max(start), time),
        }
    }

    /// When something begins to stand in for the thumbnail asked for at `asked`, if it has not come by then. The
    /// occasion counts for the first icons only, not for those scrolled into view later. The first ones wait at least
    /// as long after the reveal as if it had not been late: a window may be shown long after its icons were asked for.
    fn stand_in_from(self, asked: Asked) -> f64 {
        match self {
            IconReveal::Unshown(occasion) | IconReveal::Gathering { occasion, .. } => {
                asked.after(occasion.stand_in_delay())
            }
            IconReveal::Revealed { occasion, at, .. } if asked.0 <= at => {
                let left = occasion.stand_in_delay().saturating_sub(occasion.hold());
                asked.after(occasion.stand_in_delay()).max(at + left.as_secs_f64())
            }
            IconReveal::Revealed { .. } => asked.after(Occasion::OtherItems.stand_in_delay()),
        }
    }

    /// When an image that arrived at `arrived` begins to fade in: with those held back, or at the next beat.
    fn fade_start(self, arrived: Arrival) -> f64 {
        match self {
            IconReveal::Unshown(_) | IconReveal::Gathering { .. } => arrived.came,
            IconReveal::Revealed { at, .. } => {
                let beat = metrics::ICON_BEAT.as_secs_f64();
                at + ((arrived.came - at) / beat).ceil().max(0.0) * beat
            }
        }
    }

    /// The share (0…1) of a fade that began at `start` done at `time`. It starts and ends slowly: the decelerating
    /// curve of things that move would show half of an image within two frames.
    fn faded_in(start: f64, time: f64) -> f32 {
        let t = ((time - start) / metrics::ICON_FADE.as_secs_f64()).clamp(0.0, 1.0) as f32;
        t * t * (3.0 - 2.0 * t)
    }
}

/// How visible the icons and pictures of one paint are: as far as an [`IconReveal`] has brought them into view at the
/// time of the paint, or wholly from the start where nothing fades (reduced motion).
#[derive(Clone, Copy, Debug)]
pub struct Entrance {
    reveal: IconReveal,
    now: f64,
    fades: bool,
}

impl Entrance {
    /// For a paint at the animation clock's time `now`.
    pub fn new(reveal: IconReveal, now: f64, motion: Motion) -> Entrance {
        Entrance { reveal, now, fades: !motion.transitions_off() }
    }

    /// How visible (0…1) an image that arrived at `arrived` is.
    pub fn image(self, arrived: Arrival) -> f32 {
        self.image_at(arrived, self.now)
    }

    /// How visible (0…1) what is drawn in place of `missing` is.
    pub fn stand_in(self, missing: &Thumbnail) -> f32 {
        self.stand_in_at(missing, self.now)
    }

    /// How visible (0…1) an image that arrived at `arrived` is where it stands in for `missing`.
    pub fn standing_in(self, arrived: Arrival, missing: &Thumbnail) -> f32 {
        self.standing_in_at(arrived, missing, self.now)
    }

    /// How visible (0…1) what an image that arrived at `arrived` replaces still is under it: the image `below`, or what
    /// was drawn in its place. It goes quickly while the image is still faint: the two have different outlines, and
    /// seen together they would look like a double exposure.
    pub fn under(self, arrived: Arrival, below: Option<Arrival>) -> f32 {
        /// How visible the image is when what it replaces is gone.
        const GONE_AT: f32 = 0.4;
        let left = 1.0 - self.image(arrived) / GONE_AT;
        if left <= 0.0 {
            return 0.0;
        }
        // As visible as it was when the image began to show.
        let from = self.reveal.fade_start(arrived).min(self.now);
        let missing = arrived.asked.map_or(Thumbnail::Unasked, Thumbnail::Coming);
        let was = match below {
            Some(below) => self.standing_in_at(below, &missing, from),
            None => self.stand_in_at(&missing, from),
        };
        was * left
    }

    /// The arrival of a picture made in this paint out of an image that arrived at `arrived`: the image's own where it
    /// would be all there by now, else this paint, so the picture's fade starts from nothing.
    pub fn made_from(self, arrived: Arrival) -> Arrival {
        if self.image(arrived) >= 1.0 { arrived } else { Arrival { came: self.now, ..arrived } }
    }

    /// The entrance as this paint left it. `drew`: it painted icons or pictures; `missed`: one was not ready.
    #[must_use]
    pub(crate) fn painted(self, drew: bool, missed: bool) -> Entrance {
        Entrance { reveal: self.reveal.painted(drew, missed, self.now, self.now), ..self }
    }

    pub(crate) fn reveal(self) -> IconReveal {
        self.reveal
    }

    /// Whether the next frame differs without anything arriving.
    pub fn moves(self) -> bool {
        self.fades && self.reveal.in_motion(self.now)
    }

    fn image_at(self, arrived: Arrival, time: f64) -> f32 {
        if self.fades { self.reveal.image(arrived, time) } else { 1.0 }
    }

    fn stand_in_at(self, missing: &Thumbnail, time: f64) -> f32 {
        if self.fades { self.reveal.stand_in(missing, time) } else { 1.0 }
    }

    fn standing_in_at(self, arrived: Arrival, missing: &Thumbnail, time: f64) -> f32 {
        let there = self.image_at(arrived, time);
        match missing {
            Thumbnail::Unasked | Thumbnail::Here(_) => there,
            Thumbnail::Coming(_) | Thumbnail::Refused(_) => there.min(self.stand_in_at(missing, time)),
        }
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
