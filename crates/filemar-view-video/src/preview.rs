//! The hover preview of the video view ([`Preview`]): which video the pointer rests on, the facts of the videos
//! hovered so far, the stills of the last few ([`Stills`]) and the one job that fetches them. A tile the pointer
//! has been over for [`REST`] gets its facts, and its stills when the preview is on; both are made by one worker
//! at a time, which asks the system's video decoding and answers with [`VideoMsg`]. What a paint shows of it all
//! for the hovered tile is its [`Look`].

use crate::model::{STILLS, VideoKey, VideoPrefs, still_size};
use filemar_i18n::t;
use filemar_ui_base::notice::{self, Notice};
use filemar_view::media_tiles::bgra_image;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::{FrameSize, StillCount, Storyboard, VideoDecoder, VideoError, VideoFacts, Videos};
use filemar_view::view_link::ViewSender;
use gpui::{RenderImage, Window};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How long the pointer is over a tile before its video is asked about.
const REST: Duration = Duration::from_millis(150);
/// The videos whose stills are kept, the last hovered ones (each takes about three megabytes, and as much again
/// in the window's sprite atlas).
const MOST_BOARDS: usize = 12;
/// The videos whose facts are kept; one more forgets them all (a folder left forgets them too).
const MOST_FACTS: usize = 4000;

/// A worker's answer.
pub(crate) enum VideoMsg {
    /// The decoders the system offers, the preferred one first.
    Decoders(Vec<VideoDecoder>),
    /// The facts of a video, before its stills are made.
    Facts { key: VideoKey, facts: Result<VideoFacts, VideoError> },
    /// The job for a video is done; `stills`: what became of the stills, if they were asked for.
    Finished { key: VideoKey, stills: Option<Result<Stills, VideoError>> },
}

/// The stills of one video as images the window paints, from the video's start to its end.
pub(crate) struct Stills {
    images: Vec<Arc<RenderImage>>,
    count: StillCount,
    size: FrameSize,
}

impl Stills {
    /// Cuts a storyboard into its stills; `None` when a still is no picture.
    fn cut(board: &Storyboard) -> Option<Stills> {
        let (count, size) = (board.stills(), board.still());
        let images = (0..count.get())
            .map(|index| bgra_image(size.width(), size.height(), board.still_bgra(index)))
            .collect::<Option<Vec<_>>>()?;
        Some(Stills { images, count, size })
    }

    /// The still that shows the place at `fraction` of the video (0 the start, 1 the end).
    fn at(&self, fraction: f32) -> Option<&Arc<RenderImage>> {
        self.images.get(self.count.still_at(fraction) as usize)
    }
}

/// What is known of a video's stills.
enum Board {
    Stills(Stills),
    /// They cannot be made (a file the decoder does not read).
    Failed,
}

/// The stills of the last hovered videos, the newest last, and the images of those dropped since the last paint.
#[derive(Default)]
struct Boards {
    kept: Vec<(VideoKey, Board)>,
    /// Images no longer kept that the window may still hold in its sprite atlas.
    retired: Vec<Arc<RenderImage>>,
}

impl Boards {
    fn get(&self, key: &VideoKey) -> Option<&Board> {
        self.kept.iter().find(|(k, _)| k == key).map(|(_, board)| board)
    }

    fn put(&mut self, key: VideoKey, board: Board) {
        self.kept.retain(|(k, _)| *k != key);
        self.kept.push((key, board));
        while self.kept.len() > MOST_BOARDS {
            let (_, old) = self.kept.remove(0);
            self.retire(old);
        }
    }

    fn retire(&mut self, board: Board) {
        match board {
            Board::Stills(stills) => self.retired.extend(stills.images),
            Board::Failed => {}
        }
    }

    fn retire_all(&mut self) {
        for (_, board) in std::mem::take(&mut self.kept) {
            self.retire(board);
        }
    }

    fn drop_retired(&mut self, window: &mut Window) {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
    }
}

/// The video the pointer is over, and since when ([`filemar_ui_base::anim::now`]).
struct Hover {
    key: VideoKey,
    since: f64,
}

/// What the hovered tile shows of its video in one paint.
#[derive(Default)]
pub(crate) struct Look<'a> {
    pub(crate) facts: Option<VideoFacts>,
    /// The still under the pointer and its size in pixels.
    pub(crate) still: Option<(&'a Arc<RenderImage>, FrameSize)>,
}

#[derive(Default)]
pub(crate) struct Preview {
    /// The decoders the system offers, once a worker told them.
    offered: Option<Vec<VideoDecoder>>,
    /// A worker is asking for the decoders.
    asking: bool,
    hover: Option<Hover>,
    /// The facts of the videos asked so far; `None`: the decoder does not read the file.
    facts: HashMap<VideoKey, Option<VideoFacts>>,
    boards: Boards,
    /// The video the one job works on.
    running: Option<VideoKey>,
}

impl Preview {
    /// Asks a worker which decoders the system offers (again with every call, so a decoder installed meanwhile is
    /// found when the user refreshes the list).
    pub(crate) fn ask_decoders(&mut self, vcx: &ViewMut<'_>) {
        if self.asking {
            return;
        }
        let (send, videos) = (vcx.core.view_sender(crate::ID), vcx.host().videos());
        self.asking = filemar_ui_base::worker::detach("video-decoders", move || {
            send.send(VideoMsg::Decoders(videos.decoders()));
        });
    }

    /// The pointer is over the video `key` (`None`: over no video) in a paint at time `now`: once it has been
    /// there for [`REST`], what is missing of the video is fetched, the stills only where `prefs` want the preview.
    pub(crate) fn rest_on(&mut self, vcx: &mut ViewMut<'_>, key: Option<VideoKey>, prefs: &VideoPrefs, now: f64) {
        let Some(key) = key else {
            self.hover = None;
            return;
        };
        let since = match &self.hover {
            Some(hover) if hover.key == key => hover.since,
            _ => now,
        };
        let rested = Duration::try_from_secs_f64(now - since).unwrap_or_default();
        if rested < REST {
            vcx.repaint_after(REST - rested);
        } else {
            self.fetch(vcx, &key, prefs);
        }
        self.hover = Some(Hover { key, since });
    }

    /// The facts of video `key`, if they were asked and the decoder reads the file.
    pub(crate) fn facts_of(&self, key: &VideoKey) -> Option<VideoFacts> {
        self.facts.get(key).copied().flatten()
    }

    /// The decoder `prefs` choose among those the system offers; `None` while they are not known yet, and when the
    /// system offers none (which the user is told once).
    pub(crate) fn decoder(&self, prefs: &VideoPrefs) -> Option<VideoDecoder> {
        let decoder = prefs.decoder.pick(self.offered.as_ref()?);
        if decoder.is_none() {
            tell_no_decoder();
        }
        decoder
    }

    /// Starts the job for what is missing of video `key`, unless one is running (the paint after its end asks
    /// again for the video hovered then).
    fn fetch(&mut self, vcx: &ViewMut<'_>, key: &VideoKey, prefs: &VideoPrefs) {
        let Some(decoder) = self.decoder(prefs) else { return };
        if self.running.is_some() {
            return;
        }
        let facts = self.facts.get(key).copied();
        // Stills are made of a video whose facts are known or still to be asked, never of one the decoder refused.
        let stills = prefs.preview && self.boards.get(key).is_none() && facts != Some(None);
        if facts.is_some() && !stills {
            return;
        }
        let job = Job { key: key.clone(), decoder, facts: facts.flatten(), stills };
        let (send, videos) = (vcx.core.view_sender(crate::ID), vcx.host().videos());
        if filemar_ui_base::worker::detach("video-preview", move || job.run(videos, &send)) {
            self.running = Some(key.clone());
        } else {
            // No thread: the video stays without facts and stills instead of being asked for with every paint.
            self.facts.entry(key.clone()).or_insert(None);
            self.boards.put(key.clone(), Board::Failed);
        }
    }

    /// Takes a worker's answer; the list repaints.
    pub(crate) fn take(&mut self, vcx: &mut ViewMut<'_>, msg: VideoMsg) {
        match msg {
            VideoMsg::Decoders(decoders) => {
                crate::settings::decoders_offered(&decoders);
                (self.offered, self.asking) = (Some(decoders), false);
            }
            VideoMsg::Facts { key, facts } => {
                if self.facts.len() >= MOST_FACTS {
                    self.facts.clear();
                }
                let facts = self.known(facts);
                self.facts.insert(key, facts);
            }
            VideoMsg::Finished { key, stills } => {
                self.running = None;
                match stills.map(|stills| self.known(stills)) {
                    Some(Some(stills)) => self.boards.put(key, Board::Stills(stills)),
                    Some(None) => self.boards.put(key, Board::Failed),
                    None => {}
                }
            }
        }
        vcx.notify();
    }

    /// What a decoder's answer makes known; a decoder that is gone is told once and looked for again.
    fn known<T>(&mut self, answer: Result<T, VideoError>) -> Option<T> {
        match answer {
            Ok(value) => Some(value),
            Err(VideoError::NoDecoder) => {
                tell_no_decoder();
                self.offered = Some(Vec::new());
                None
            }
            Err(VideoError::Unsupported | VideoError::Io(_)) => None,
        }
    }

    /// What the tile of video `key` shows while hovered, the pointer at `fraction` of its width.
    pub(crate) fn look(&self, key: &VideoKey, fraction: f32) -> Look<'_> {
        let facts = self.facts_of(key);
        let still = match self.boards.get(key) {
            Some(Board::Stills(stills)) => stills.at(fraction).map(|image| (image, stills.size)),
            Some(Board::Failed) | None => None,
        };
        Look { facts, still }
    }

    /// Whether the pointer is over a video: its moves then choose the still, so each one repaints.
    pub(crate) fn follows_pointer(&self) -> bool {
        self.hover.is_some()
    }

    /// The shown folder is left: its videos' facts are not asked for again.
    pub(crate) fn folder_left(&mut self) {
        self.facts.clear();
        self.hover = None;
    }

    /// The view is not shown any more: its stills leave the window's sprite atlas.
    pub(crate) fn release(&mut self, window: &mut Window) {
        self.hover = None;
        self.boards.retire_all();
        self.boards.drop_retired(window);
    }

    /// Frees the sprite atlas space of the stills dropped since the last paint.
    pub(crate) fn drop_retired(&mut self, window: &mut Window) {
        self.boards.drop_retired(window);
    }
}

/// What one worker fetches of a video.
struct Job {
    key: VideoKey,
    decoder: VideoDecoder,
    /// The video's facts, if they are known already.
    facts: Option<VideoFacts>,
    /// Whether the stills are wanted too.
    stills: bool,
}

impl Job {
    /// Runs on a worker: the facts first (the hovered tile shows them while the stills are made), then the stills.
    fn run(self, videos: &dyn Videos, send: &ViewSender) {
        let facts = self.facts.or_else(|| {
            let answer = videos.facts(self.decoder, &self.key.path);
            let facts = answer.as_ref().ok().copied();
            send.send(VideoMsg::Facts { key: self.key.clone(), facts: answer });
            facts
        });
        let stills = facts.filter(|_| self.stills).map(|facts| {
            videos
                .storyboard(self.decoder, &self.key.path, &facts, still_size(facts.size), STILLS)
                .and_then(|board| Stills::cut(&board).ok_or(VideoError::Unsupported))
        });
        send.send(VideoMsg::Finished { key: self.key, stills });
    }
}

/// Tells the user once per run that the system has no video decoder.
pub(crate) fn tell_no_decoder() {
    // Process-wide: every tab's video view would otherwise tell it again.
    static TOLD: AtomicBool = AtomicBool::new(false);
    if !TOLD.swap(true, Ordering::Relaxed) {
        notice::post(Notice::info(t("video.no_decoder")));
    }
}
