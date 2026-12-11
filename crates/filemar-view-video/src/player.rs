//! Playback in the video view ([`Player`]): the one video that plays in its tile, without sound. A thread of its
//! own ([`Job`]) asks the system's video decoding for the frames, waits for each frame's time and puts it where
//! the next paint takes it ([`Link`]); the paint makes an image of it and frees the one before. A paused video's
//! thread reads no further, which holds the decoder still. A jump starts the frames anew at the new place. What
//! the playing tile shows in a paint is its [`Playback`].

use crate::model::{VideoKey, frame_size};
use crate::preview::{VideoMsg, tell_no_decoder};
use filemar_fs::listing::ItemIx;
use filemar_view::core::{ListCore, NamedRef};
use filemar_view::media_tiles::{ButtonSign, bgra_image};
use filemar_view::view_host::{FrameSize, VideoDecoder, VideoError, VideoFacts, VideoFrame, VideoPosition, Videos};
use filemar_view::view_link::ViewSender;
use gpui::{RenderImage, Window};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long the first frames take to fade in over the thumbnail, in seconds.
const FADE: f64 = 0.2;
/// A frame this late is shown at once and the frames after it are timed from it: a decoder slower than the video
/// plays it slowly instead of ever further behind.
const LATE: Duration = Duration::from_millis(100);
/// After this many frames no paint took (the list is hidden) the thread waits for a paint.
const MOST_UNTAKEN: u32 = 30;

/// One start of a video: the messages of an earlier one are told apart from the playing one's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run(u64);

/// The playing thread's message.
pub(crate) struct PlayMsg {
    run: Run,
    event: PlayEvent,
}

enum PlayEvent {
    /// A frame waits to be painted.
    Frame,
    /// The thread ended: the video's end was reached, or why it cannot be played.
    Over(Result<(), VideoError>),
}

/// What the list's thread and the playing thread share.
#[derive(Default)]
struct Link {
    state: Mutex<LinkState>,
    /// Told whenever the list's thread changed the state.
    changed: Condvar,
}

#[derive(Default)]
struct LinkState {
    stopped: bool,
    paused: bool,
    /// The place to go on from, asked for by a click on the progress line.
    jump: Option<VideoPosition>,
    /// One frame is to be shown also while paused: the first one after a jump.
    owed: bool,
    /// The frame the next paint takes.
    frame: Option<VideoFrame>,
    /// The frames put since a paint last took one.
    untaken: u32,
}

/// What the playing thread does next.
enum Step {
    Read,
    Jump(VideoPosition),
    Stop,
}

/// When the frames of a stream are due: the frame at `first` at `started`, the others as far after it as they are
/// apart in the video.
struct Clock {
    started: Instant,
    first: VideoPosition,
}

impl Clock {
    /// The clock by which the frame at `first` is due now.
    fn starting_at(first: VideoPosition) -> Clock {
        Clock { started: Instant::now(), first }
    }

    fn due(&self, at: VideoPosition) -> Instant {
        self.started + at.from_start().saturating_sub(self.first.from_start())
    }
}

impl Link {
    fn lock(&self) -> MutexGuard<'_, LinkState> {
        // The state is plain values, whole after every statement: a thread that panicked left it usable.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state from the list's thread and wakes the playing thread.
    fn change(&self, change: impl FnOnce(&mut LinkState)) {
        change(&mut self.lock());
        self.changed.notify_all();
    }

    /// The frame put since the last call, for the paint.
    fn take_frame(&self) -> Option<VideoFrame> {
        let mut state = self.lock();
        let frame = state.frame.take();
        state.untaken = 0;
        drop(state);
        self.changed.notify_all();
        frame
    }

    /// On the playing thread, before a frame is read: waits while the video is paused or no paint takes its
    /// frames (then `clock` is forgotten: the next frame is due at once).
    fn next_step(&self, clock: &mut Option<Clock>) -> Step {
        let mut state = self.lock();
        loop {
            if state.stopped {
                return Step::Stop;
            }
            if let Some(to) = state.jump.take() {
                state.owed = true;
                return Step::Jump(to);
            }
            if (state.paused && !state.owed) || state.untaken >= MOST_UNTAKEN {
                *clock = None;
                state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
            } else {
                return Step::Read;
            }
        }
    }

    /// On the playing thread: waits until `frame` is due by `clock` and puts it for the next paint; returns
    /// whether the list is to be woken for it (not when a frame was waiting already, or when the frame was dropped
    /// because the video was stopped or jumps elsewhere).
    fn show(&self, frame: VideoFrame, clock: &mut Option<Clock>) -> bool {
        let mut state = self.lock();
        loop {
            if state.stopped || state.jump.is_some() {
                return false;
            }
            if state.owed {
                *clock = Some(Clock::starting_at(frame.at()));
                break;
            }
            if state.paused {
                *clock = None;
                state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            let due = clock.get_or_insert_with(|| Clock::starting_at(frame.at())).due(frame.at());
            let now = Instant::now();
            if now >= due {
                if now - due > LATE {
                    *clock = Some(Clock::starting_at(frame.at()));
                }
                break;
            }
            state = self.changed.wait_timeout(state, due - now).unwrap_or_else(PoisonError::into_inner).0;
        }
        state.owed = false;
        let waiting = state.frame.replace(frame).is_some();
        state.untaken = if waiting { state.untaken + 1 } else { 0 };
        !waiting
    }
}

/// What the playing thread is given.
struct Job {
    run: Run,
    key: VideoKey,
    decoder: VideoDecoder,
    /// The video's facts, if they are known already.
    facts: Option<VideoFacts>,
    /// The tile's size in pixels.
    tile: FrameSize,
    link: Arc<Link>,
}

impl Job {
    fn run(self, videos: &dyn Videos, send: &ViewSender) {
        let over = self.play(videos, send);
        send.send(PlayMsg { run: self.run, event: PlayEvent::Over(over) });
    }

    /// Plays to the video's end or until the list stops it.
    fn play(&self, videos: &dyn Videos, send: &ViewSender) -> Result<(), VideoError> {
        let facts = match self.facts {
            Some(facts) => facts,
            None => {
                let answer = videos.facts(self.decoder, &self.key.path);
                let facts = answer.as_ref().ok().copied();
                // The hover preview keeps the facts (and tells of a decoder that is gone).
                send.send(VideoMsg::Facts { key: self.key.clone(), facts: answer });
                facts.ok_or(VideoError::Unsupported)?
            }
        };
        let size = frame_size(facts.size, self.tile);
        let mut from = VideoPosition::START;
        loop {
            let mut stream = videos.play(self.decoder, &self.key.path, size, from)?;
            let mut clock = None;
            from = loop {
                match self.link.next_step(&mut clock) {
                    Step::Read => {}
                    Step::Jump(to) => break to,
                    Step::Stop => return Ok(()),
                }
                let Some(frame) = stream.next_frame()? else { return Ok(()) };
                if self.link.show(frame, &mut clock) {
                    send.send(PlayMsg { run: self.run, event: PlayEvent::Frame });
                }
            };
        }
    }
}

/// The frame a playing tile shows.
pub(crate) struct Shown {
    pub(crate) image: Arc<RenderImage>,
    pub(crate) size: FrameSize,
    /// Its place in the video.
    pub(crate) at: VideoPosition,
    /// Whether it hides what is below it (not while it fades in).
    pub(crate) opaque: bool,
}

/// The video that plays.
struct Playing {
    run: Run,
    key: VideoKey,
    /// Its item in the list, found again after a refresh.
    item: NamedRef,
    link: Arc<Link>,
    paused: bool,
    shown: Option<Shown>,
    /// When its first frame was shown ([`filemar_ui_base::anim::now`]).
    first_shown: Option<f64>,
}

impl Playing {
    fn sign(&self) -> ButtonSign {
        if self.paused { ButtonSign::Play } else { ButtonSign::Pause }
    }
}

impl Drop for Playing {
    /// The thread ends, and its decoder with it.
    fn drop(&mut self) {
        self.link.change(|state| state.stopped = true);
    }
}

/// What starts a video.
pub(crate) struct Start {
    pub(crate) key: VideoKey,
    pub(crate) item: NamedRef,
    pub(crate) decoder: VideoDecoder,
    /// The video's facts, if they are known already.
    pub(crate) facts: Option<VideoFacts>,
    /// The tile's size in pixels.
    pub(crate) tile: FrameSize,
}

/// What the playing tile shows in one paint.
#[derive(Clone, Copy)]
pub(crate) struct Playback<'a> {
    /// The tile's item.
    pub(crate) item: ItemIx,
    pub(crate) key: &'a VideoKey,
    /// The frame, once the first one is there.
    pub(crate) shown: Option<&'a Shown>,
    /// What a click on the tile's button does now.
    pub(crate) sign: ButtonSign,
}

impl Playback<'_> {
    /// Whether the video is held where it is.
    pub(crate) fn paused(self) -> bool {
        self.sign == ButtonSign::Play
    }
}

#[derive(Default)]
pub(crate) struct Player {
    playing: Option<Playing>,
    /// The videos started so far.
    runs: u64,
    /// Frames no longer shown that the window may still hold in its sprite atlas.
    retired: Vec<Arc<RenderImage>>,
}

impl Player {
    /// Plays the video of `start` from its beginning, in place of the one that plays.
    pub(crate) fn start(&mut self, start: Start, videos: &'static dyn Videos, send: ViewSender) {
        self.stop();
        self.runs += 1;
        let (run, link) = (Run(self.runs), Arc::new(Link::default()));
        let job = Job {
            run,
            key: start.key.clone(),
            decoder: start.decoder,
            facts: start.facts,
            tile: start.tile,
            link: link.clone(),
        };
        if filemar_ui_base::worker::detach("video-player", move || job.run(videos, &send)) {
            self.playing = Some(Playing {
                run,
                key: start.key,
                item: start.item,
                link,
                paused: false,
                shown: None,
                first_shown: None,
            });
        }
    }

    /// Ends the playing video; its tile shows its thumbnail again.
    pub(crate) fn stop(&mut self) {
        if let Some(mut playing) = self.playing.take() {
            self.retired.extend(playing.shown.take().map(|shown| shown.image));
        }
    }

    pub(crate) fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Whether the video `key` is the one that plays (paused or not).
    pub(crate) fn plays(&self, key: &VideoKey) -> bool {
        self.playing.as_ref().is_some_and(|playing| playing.key == *key)
    }

    /// Whether the video `key` is the one that plays and it is not paused.
    pub(crate) fn runs(&self, key: &VideoKey) -> bool {
        self.playing.as_ref().is_some_and(|playing| playing.key == *key && !playing.paused)
    }

    /// What a click on the button of the playing video's tile does: pause it, or let the paused one go on.
    /// `None` when nothing plays.
    pub(crate) fn sign(&self) -> Option<ButtonSign> {
        self.playing.as_ref().map(Playing::sign)
    }

    /// Holds the playing video where it is.
    pub(crate) fn pause(&mut self) {
        self.set_paused(true);
    }

    /// Lets the paused video go on.
    pub(crate) fn resume(&mut self) {
        self.set_paused(false);
    }

    fn set_paused(&mut self, paused: bool) {
        if let Some(playing) = &mut self.playing {
            playing.paused = paused;
            playing.link.change(|state| state.paused = paused);
        }
    }

    /// Goes on at `to`; a paused video shows the frame there and stays paused.
    pub(crate) fn jump(&mut self, to: VideoPosition) {
        if let Some(playing) = &self.playing {
            playing.link.change(|state| state.jump = Some(to));
        }
    }

    /// Takes the playing thread's message.
    pub(crate) fn take(&mut self, msg: PlayMsg) {
        if self.playing.as_ref().is_none_or(|playing| playing.run != msg.run) {
            return;
        }
        match msg.event {
            // The paint that follows takes the frame.
            PlayEvent::Frame => {}
            PlayEvent::Over(over) => {
                if let Err(VideoError::NoDecoder) = over {
                    tell_no_decoder();
                }
                self.stop();
            }
        }
    }

    /// The playing video's item in the list; `None` when nothing plays or the list has the item no more.
    pub(crate) fn item(&mut self, core: &mut ListCore) -> Option<ItemIx> {
        core.resolve_named(&mut self.playing.as_mut()?.item)
    }

    /// In a paint at time `now`: makes the frame that arrived since the last paint the one shown and frees the
    /// images shown before.
    pub(crate) fn advance(&mut self, window: &mut Window, now: f64) {
        if let Some(playing) = &mut self.playing
            && let Some(frame) = playing.link.take_frame()
        {
            let first_shown = *playing.first_shown.get_or_insert(now);
            let opacity = ((now - first_shown) / FADE).clamp(0.0, 1.0);
            let (size, at) = (frame.size(), frame.at());
            let mut bgra = frame.into_bgra();
            if opacity < 1.0 {
                // GPUI images have no opacity of their own: the fade is in the pixels.
                let alpha = (opacity * 255.0).round() as u8;
                bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = alpha);
            }
            if let Some(image) = bgra_image(size.width(), size.height(), bgra) {
                let shown = Shown { image, size, at, opaque: opacity >= 1.0 };
                self.retired.extend(playing.shown.replace(shown).map(|old| old.image));
            }
        }
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
    }

    /// What the tile of `item` (the playing video's item) shows.
    pub(crate) fn playback(&self, item: ItemIx) -> Option<Playback<'_>> {
        let playing = self.playing.as_ref()?;
        Some(Playback { item, key: &playing.key, shown: playing.shown.as_ref(), sign: playing.sign() })
    }

    /// The view is not shown any more: the video ends and its frames leave the window's sprite atlas.
    pub(crate) fn release(&mut self, window: &mut Window) {
        self.stop();
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
    }
}
