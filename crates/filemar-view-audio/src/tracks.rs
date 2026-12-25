//! What the audio view knows of the tracks it shows ([`Tracks`]): each track's tags and cover ([`TrackInfo`]), the
//! cover pictures as images the window paints ([`Covers`], one image per picture however many tracks show it) and
//! the one job that reads them. A paint names the tracks in view it knows nothing of; one worker at a time reads
//! a batch of them ([`Batch`]: the tags, then the picture in the file, else the folder's `cover.jpg` or
//! `folder.jpg`) and answers with [`TrackMsg`].

use crate::model::{CoverId, FolderCover, TrackInfo, TrackKey};
use crate::theme::COVER_PX;
use filemar_audio::tags::{CoverArt, TrackTags, read_track};
use filemar_fs::path::LocalPath;
use filemar_ui_base::anim;
use filemar_view::icon::Arrival;
use filemar_view::media_tiles::{Picture, bgra_image};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_link::ViewSender;
use gpui::{RenderImage, Window};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

/// The tracks one batch reads at most: the next batch is of what is in view then.
const BATCH: usize = 48;
/// The tracks a worker answers with at once.
const ANSWER: usize = 8;
/// The tracks whose tags are kept; one more forgets them all (a folder left forgets them too).
const MOST_TRACKS: usize = 20_000;
/// The cover images kept beyond those the last paint showed (each takes up to 400 kilobytes, and as much again
/// in the window's sprite atlas).
const MOST_COVERS: usize = 300;

/// A decoded cover picture: `width` × `height` pixels as BGRA, rows top to bottom.
pub(crate) struct CoverPixels {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

impl CoverPixels {
    /// Decodes `art` and scales it down so its longer side is [`COVER_PX`]; `None` when it is no picture.
    fn of(art: &CoverArt) -> Option<CoverPixels> {
        let picture = image::load_from_memory(art.bytes()).ok()?;
        let small = picture.thumbnail(COVER_PX, COVER_PX).into_rgba8();
        let (width, height) = small.dimensions();
        let mut bgra = small.into_raw();
        for pixel in bgra.as_chunks_mut::<4>().0 {
            // A cover covers its tile: red and blue change places, and whatever was see-through is not.
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Some(CoverPixels { width, height, bgra })
    }
}

/// The cover a worker found for a track.
pub(crate) enum CoverRead {
    /// The track has none.
    None,
    /// A picture the view has, or was sent earlier in the batch.
    Known(CoverId),
    /// A picture read and decoded for this track.
    New(CoverId, CoverPixels),
}

/// One track as a worker read it.
pub(crate) struct TrackAnswer {
    key: TrackKey,
    info: TrackInfo,
    cover: CoverRead,
}

/// A worker's answer.
pub(crate) enum TrackMsg {
    /// Some tracks of a batch.
    Read(Vec<TrackAnswer>),
    /// The batch is done.
    Done,
}

/// A cover picture as the window paints it.
struct CoverImage {
    image: Arc<RenderImage>,
    width: u32,
    height: u32,
    /// The paint that last showed it.
    shown: u64,
}

/// The cover pictures as images, and those dropped since the last paint.
#[derive(Default)]
struct Covers {
    images: HashMap<CoverId, CoverImage>,
    /// The paints so far.
    paints: u64,
    /// Images no longer kept that the window may still hold in its sprite atlas.
    retired: Vec<Arc<RenderImage>>,
}

impl Covers {
    /// Keeps `pixels` as the image of picture `id`; returns whether they are a picture.
    fn put(&mut self, id: CoverId, pixels: CoverPixels) -> bool {
        let (width, height) = (pixels.width, pixels.height);
        let Some(image) = bgra_image(width, height, pixels.bgra) else { return false };
        let old = self.images.insert(id, CoverImage { image, width, height, shown: self.paints });
        self.retired.extend(old.map(|old| old.image));
        true
    }

    /// The image of picture `id` for this paint.
    fn show(&mut self, id: CoverId) -> Option<Picture<'_>> {
        let cover = self.images.get_mut(&id)?;
        cover.shown = self.paints;
        Some(Picture { image: &cover.image, width: cover.width, height: cover.height })
    }

    /// A paint is over: beyond [`MOST_COVERS`], the images it did not show go, the longest unseen first; then the
    /// sprite atlas space of everything dropped is freed.
    fn end_paint(&mut self, window: &mut Window) {
        if self.images.len() > MOST_COVERS {
            let mut unseen: Vec<(u64, CoverId)> =
                self.images.iter().filter(|(_, c)| c.shown < self.paints).map(|(id, c)| (c.shown, *id)).collect();
            unseen.sort_unstable_by_key(|&(shown, _)| shown);
            let extra = self.images.len() - MOST_COVERS;
            for (_, id) in unseen.into_iter().take(extra) {
                self.retired.extend(self.images.remove(&id).map(|cover| cover.image));
            }
        }
        self.paints += 1;
        self.drop_retired(window);
    }

    fn retire_all(&mut self) {
        self.retired.extend(self.images.drain().map(|(_, cover)| cover.image));
    }

    fn drop_retired(&mut self, window: &mut Window) {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
    }
}

/// What a tile shows of its track in one paint.
pub(crate) enum Look<'a> {
    /// Nothing is known of the track yet.
    Unread,
    /// The track, read at this time, and its cover picture.
    Cover(&'a TrackInfo, Arrival, Picture<'a>),
    /// The track, read at this time, has no picture: its tile is drawn.
    Drawn(&'a TrackInfo, Arrival),
}

impl<'a> Look<'a> {
    pub(crate) fn info(&self) -> Option<&'a TrackInfo> {
        match self {
            Look::Unread => None,
            Look::Cover(info, ..) | Look::Drawn(info, _) => Some(info),
        }
    }
}

/// A track that was read, and when the view got it.
struct ReadTrack {
    info: TrackInfo,
    arrived: Arrival,
}

#[derive(Default)]
pub(crate) struct Tracks {
    /// The tracks read so far.
    infos: HashMap<TrackKey, ReadTrack>,
    covers: Covers,
    /// The tracks in view the last paint knew nothing of, in the order of their tiles.
    wanted: Vec<TrackKey>,
    /// The running batch: set to end it early.
    running: Option<Arc<AtomicBool>>,
}

impl Tracks {
    /// What the tile of track `key` shows in this paint; a track nothing is known of is read after the paint.
    /// With `pictures` off every track's tile is drawn.
    pub(crate) fn look(&mut self, key: &TrackKey, pictures: bool) -> Look<'_> {
        // A track whose picture was dropped meanwhile is read again.
        if let Some(ReadTrack { info: TrackInfo { cover: Some(id), .. }, .. }) = self.infos.get(key)
            && !self.covers.images.contains_key(id)
        {
            self.infos.remove(key);
        }
        let Some(&ReadTrack { ref info, arrived }) = self.infos.get(key) else {
            if self.wanted.len() < BATCH {
                self.wanted.push(key.clone());
            }
            return Look::Unread;
        };
        match info.cover.filter(|_| pictures).and_then(|id| self.covers.show(id)) {
            Some(picture) => Look::Cover(info, arrived, picture),
            None => Look::Drawn(info, arrived),
        }
    }

    /// What was read of track `key`.
    pub(crate) fn info(&self, key: &TrackKey) -> Option<&TrackInfo> {
        self.infos.get(key).map(|read| &read.info)
    }

    /// A paint is over: the tracks it knew nothing of are read, unless a batch is running (the paint after its
    /// end asks again for what is in view then), and cover images long unseen are dropped.
    pub(crate) fn end_paint(&mut self, vcx: &ViewMut<'_>, window: &mut Window) {
        self.covers.end_paint(window);
        let keys = std::mem::take(&mut self.wanted);
        if keys.is_empty() || self.running.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let batch = Batch { keys, known: self.covers.images.keys().copied().collect(), stop: stop.clone() };
        let (send, keys) = (vcx.core.view_sender(crate::ID), batch.keys.clone());
        if filemar_ui_base::worker::detach("audio-tracks", move || batch.run(&send)) {
            self.running = Some(stop);
        } else {
            // No thread: the tracks are shown without tags instead of being asked for with every paint.
            let arrived = Arrival::at(anim::now());
            let unread = || ReadTrack { info: TrackInfo { tags: TrackTags::default(), cover: None }, arrived };
            self.infos.extend(keys.into_iter().map(|key| (key, unread())));
        }
    }

    /// Takes a worker's answer; the list repaints.
    pub(crate) fn take(&mut self, vcx: &mut ViewMut<'_>, msg: TrackMsg) {
        match msg {
            TrackMsg::Read(answers) => {
                if self.infos.len() + answers.len() > MOST_TRACKS {
                    self.infos.clear();
                }
                // One arrival for the answer: its tiles come into view together.
                let arrived = Arrival::at(anim::now());
                for TrackAnswer { key, mut info, cover } in answers {
                    info.cover = match cover {
                        CoverRead::None => None,
                        CoverRead::Known(id) => Some(id),
                        CoverRead::New(id, pixels) => self.covers.put(id, pixels).then_some(id),
                    };
                    self.infos.insert(key, ReadTrack { info, arrived });
                }
            }
            TrackMsg::Done => self.running = None,
        }
        vcx.notify();
    }

    /// The shown folder is left: its tracks are forgotten and the running batch ends early.
    pub(crate) fn folder_left(&mut self) {
        self.infos.clear();
        self.wanted.clear();
        if let Some(stop) = &self.running {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// The view is not shown any more: its covers leave the window's sprite atlas.
    pub(crate) fn release(&mut self, window: &mut Window) {
        self.folder_left();
        self.covers.retire_all();
        self.covers.drop_retired(window);
    }
}

/// What one worker reads: the tracks, and the pictures the view has already.
struct Batch {
    keys: Vec<TrackKey>,
    known: HashSet<CoverId>,
    stop: Arc<AtomicBool>,
}

impl Batch {
    /// Runs on a worker: reads track after track and answers every [`ANSWER`] of them, so the first tiles fill
    /// while the others are read.
    fn run(mut self, send: &ViewSender) {
        let mut folders = FolderCovers::default();
        let mut answers = Vec::new();
        for key in std::mem::take(&mut self.keys) {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            answers.push(self.read(key, &mut folders));
            if answers.len() >= ANSWER {
                send.send(TrackMsg::Read(std::mem::take(&mut answers)));
            }
        }
        if !answers.is_empty() {
            send.send(TrackMsg::Read(answers));
        }
        send.send(TrackMsg::Done);
    }

    /// Reads one track: a file whose tags cannot be read is a track without tags, with its folder's cover.
    fn read(&mut self, key: TrackKey, folders: &mut FolderCovers) -> TrackAnswer {
        let read = read_track(&key.path).unwrap_or_default();
        let cover = match &read.cover {
            Some(art) => self.cover(CoverId::embedded(art.bytes()), || Some(art.clone())),
            None => CoverRead::None,
        };
        let cover = match cover {
            CoverRead::None => match folders.of(&key.path) {
                Some((id, path)) => self.cover(id, || std::fs::read(path).ok().map(CoverArt::encoded)),
                None => CoverRead::None,
            },
            found => found,
        };
        TrackAnswer { key, info: TrackInfo { tags: read.tags, cover: None }, cover }
    }

    /// The cover of picture `id`, whose bytes `art` gives: decoded unless the view has it or it was sent before;
    /// none when it is no picture.
    fn cover(&mut self, id: CoverId, art: impl FnOnce() -> Option<CoverArt>) -> CoverRead {
        if self.known.contains(&id) {
            return CoverRead::Known(id);
        }
        match art().as_ref().and_then(CoverPixels::of) {
            Some(pixels) => {
                self.known.insert(id);
                CoverRead::New(id, pixels)
            }
            None => CoverRead::None,
        }
    }
}

/// The cover files of the folders a batch came by, so a folder is looked through once per batch.
#[derive(Default)]
struct FolderCovers(HashMap<PathBuf, Option<(CoverId, PathBuf)>>);

impl FolderCovers {
    /// The cover file of the folder the track at `track` lies in, and which picture it is.
    fn of(&mut self, track: &LocalPath) -> Option<(CoverId, &Path)> {
        let folder = track.as_path().parent()?;
        let found = self.0.entry(folder.to_owned()).or_insert_with(|| find_cover(folder));
        found.as_ref().map(|(id, path)| (*id, path.as_path()))
    }
}

/// Looks through `folder` for its cover file: `cover.jpg` before `folder.jpg`, whatever the letters' case.
fn find_cover(folder: &Path) -> Option<(CoverId, PathBuf)> {
    let entry = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| Some((FolderCover::of(&entry.file_name())?, entry)))
        .min_by_key(|(kind, _)| *kind)?
        .1;
    let meta = entry.metadata().ok().filter(|meta| meta.is_file())?;
    let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    let path = entry.path();
    Some((CoverId::file(&path, modified, meta.len()), path))
}
