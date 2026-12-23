//! The one player of the program ([`Player`], behind the port [`Audio`]): it plays one track at a time from a
//! file on this computer, so two windows never sound at once. A thread of its own holds the output device and
//! the decoder and takes the callers' orders ([`Order`]); what plays is read as a [`PlayerState`], which every
//! order changes at once for the caller and the thread confirms. The device is opened when a track starts and
//! given back when it ends. When the device goes away while a track plays (headphones pulled), the thread opens
//! the system's new default device and goes on at the place reached. A jump opens the file anew at the place
//! asked for, so the thread never waits for a device that may be gone. A track that cannot be played is told as
//! a [`Failure`], once.

use crate::spectrum::{Sounding, Tap, Tapped};
use crate::{AudioError, TrackPosition, Volume};
use filemar_fs::path::LocalPath;
use rodio::cpal::ErrorKind;
use rodio::decoder::DecoderError;
use rodio::{Decoder, DeviceSinkBuilder, DeviceSinkError, MixerDeviceSink, Source as _};
use std::fs::File;
use std::io::BufReader;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How often the thread looks at a playing track (its place, its end).
const TICK: Duration = Duration::from_millis(100);
/// How often and how far apart a new device is looked for after the old one went away.
const DEVICE_TRIES: u32 = 10;
const DEVICE_WAIT: Duration = Duration::from_millis(300);

/// The program's sound as its callers use it. Every call returns at once; the sound follows on the player's own
/// thread.
pub trait Audio: Sync {
    /// Plays `track` from its start, in place of what plays.
    fn play(&self, track: LocalPath);
    /// Holds the playing track at its place.
    fn pause(&self);
    /// Lets a paused track go on.
    fn resume(&self);
    /// Goes on at `to`; a paused track stays paused.
    fn seek(&self, to: TrackPosition);
    /// Ends the track.
    fn stop(&self);
    /// How loud this and every later track plays.
    fn set_volume(&self, volume: Volume);
    /// What plays.
    fn state(&self) -> PlayerState;
    /// What sounds just now; silence while nothing plays or the track is paused.
    fn sounding(&self) -> Sounding;
    /// The track that could not be played since the last call, and why.
    fn take_failure(&self) -> Option<Failure>;
}

/// What a track in the player is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Asked for, not sounding yet: the device and the file are being opened.
    Starting,
    Playing,
    Paused,
}

/// The track in the player.
#[derive(Clone, Debug)]
pub struct NowPlaying {
    track: LocalPath,
    phase: Phase,
    /// The track's length, where the decoder knows it.
    length: Option<Duration>,
    /// The place reached at `taken`.
    position: TrackPosition,
    taken: Instant,
}

impl NowPlaying {
    pub fn track(&self) -> &LocalPath {
        &self.track
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn length(&self) -> Option<Duration> {
        self.length
    }

    /// The place reached now: a playing track has gone on since the thread last looked.
    pub fn position(&self) -> TrackPosition {
        match self.phase {
            Phase::Playing => self.position.advanced(self.taken.elapsed(), self.length),
            Phase::Starting | Phase::Paused => self.position,
        }
    }
}

/// What the player is doing.
#[derive(Clone, Debug)]
pub enum PlayerState {
    /// Nothing plays.
    Idle,
    /// A track plays, is paused or about to start.
    Active(NowPlaying),
}

impl PlayerState {
    /// The track in the player, if there is one.
    pub fn active(&self) -> Option<&NowPlaying> {
        match self {
            PlayerState::Idle => None,
            PlayerState::Active(now) => Some(now),
        }
    }
}

/// A track that could not be played.
#[derive(Clone, Debug)]
pub struct Failure {
    pub track: LocalPath,
    pub error: AudioError,
}

/// What a caller asks of the player's thread.
enum Order {
    Play(LocalPath),
    Pause,
    Resume,
    Seek(TrackPosition),
    Stop,
    Volume(Volume),
}

/// What the thread is told.
enum Msg {
    /// A caller's order, the `serial`th one.
    Order { serial: u64, order: Order },
    /// The device of output `output` went away.
    DeviceLost { output: u64 },
}

/// What the callers and the thread share.
struct Shared {
    state: PlayerState,
    failure: Option<Failure>,
    volume: Volume,
    /// The orders given so far. The thread's view of what plays counts only once it has carried out them all:
    /// until then the callers' own change of `state` is newer.
    issued: u64,
}

/// The program's player. Made once; its thread starts with the first order and lives as long as the program.
pub struct Player {
    shared: Arc<Mutex<Shared>>,
    /// The last samples sent to the device.
    tap: Arc<Tap>,
    thread: Mutex<Option<Sender<Msg>>>,
}

impl Default for Player {
    fn default() -> Self {
        Player::new()
    }
}

impl Player {
    pub fn new() -> Player {
        let shared = Shared { state: PlayerState::Idle, failure: None, volume: Volume::FULL, issued: 0 };
        Player { shared: Arc::new(Mutex::new(shared)), tap: Arc::new(Tap::new()), thread: Mutex::new(None) }
    }

    /// Changes the shared state as `order` will and hands the order to the thread. Without a thread (it could
    /// not be started) a track to play fails and nothing else happens.
    fn order(&self, order: Order, change: impl FnOnce(&mut Shared)) {
        let mut thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        let mut shared = lock(&self.shared);
        change(&mut shared);
        shared.issued += 1;
        let serial = shared.issued;
        drop(shared);
        let tx = match &*thread {
            Some(tx) => tx.clone(),
            None => {
                let (tx, rx) = channel();
                let worker = Worker::new(self.shared.clone(), self.tap.clone(), tx.clone(), rx);
                let started = std::thread::Builder::new().name("audio-player".into()).spawn(move || worker.run());
                if started.is_ok() {
                    *thread = Some(tx.clone());
                }
                tx
            }
        };
        // No thread takes the order when it could not be started: its receiver is gone then.
        if let Err(unsent) = tx.send(Msg::Order { serial, order }) {
            let mut shared = lock(&self.shared);
            shared.state = PlayerState::Idle;
            if let Msg::Order { order: Order::Play(track), .. } = unsent.0 {
                shared.failure = Some(Failure { track, error: AudioError::NoDevice });
            }
        }
    }
}

impl Audio for Player {
    fn play(&self, track: LocalPath) {
        let now = NowPlaying {
            track: track.clone(),
            phase: Phase::Starting,
            length: None,
            position: TrackPosition::START,
            taken: Instant::now(),
        };
        self.order(Order::Play(track), |shared| shared.state = PlayerState::Active(now));
    }

    fn pause(&self) {
        self.order(Order::Pause, |shared| {
            if let PlayerState::Active(now) = &mut shared.state
                && now.phase == Phase::Playing
            {
                (now.position, now.taken, now.phase) = (now.position(), Instant::now(), Phase::Paused);
            }
        });
    }

    fn resume(&self) {
        self.order(Order::Resume, |shared| {
            if let PlayerState::Active(now) = &mut shared.state
                && now.phase == Phase::Paused
            {
                (now.taken, now.phase) = (Instant::now(), Phase::Playing);
            }
        });
    }

    fn seek(&self, to: TrackPosition) {
        self.order(Order::Seek(to), |shared| {
            if let PlayerState::Active(now) = &mut shared.state {
                (now.position, now.taken) = (to, Instant::now());
            }
        });
    }

    fn stop(&self) {
        self.order(Order::Stop, |shared| shared.state = PlayerState::Idle);
    }

    fn set_volume(&self, volume: Volume) {
        if lock(&self.shared).volume != volume {
            self.order(Order::Volume(volume), |shared| shared.volume = volume);
        }
    }

    fn state(&self) -> PlayerState {
        lock(&self.shared).state.clone()
    }

    fn sounding(&self) -> Sounding {
        match lock(&self.shared).state.active().map(NowPlaying::phase) {
            Some(Phase::Playing) => self.tap.sounding(),
            Some(Phase::Starting | Phase::Paused) | None => Sounding::SILENCE,
        }
    }

    fn take_failure(&self) -> Option<Failure> {
        lock(&self.shared).failure.take()
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    // Plain values, whole after every statement: a thread that panicked left them usable.
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A track sounding on a device.
struct Session {
    track: LocalPath,
    length: Option<Duration>,
    paused: bool,
    /// Which opening of a device this is: a lost device's message names it.
    output: u64,
    /// The place the track was last opened at: `player` counts the time from there.
    base: TrackPosition,
    player: rodio::Player,
    /// The device; the sound ends when it is dropped. Declared after `player`, so the player goes first.
    sink: MixerDeviceSink,
}

impl Session {
    /// The place reached.
    fn position(&self) -> TrackPosition {
        self.base.advanced(self.player.get_pos(), self.length)
    }
}

/// A track's file opened for decoding.
struct Opened {
    decoder: Decoder<BufReader<File>>,
    length: Option<Duration>,
    /// The place the decoder is at.
    at: TrackPosition,
}

impl Opened {
    /// Opens `track` at `from`.
    fn at(track: &LocalPath, from: TrackPosition) -> Result<Opened, AudioError> {
        let mut decoder = Decoder::try_from(File::open(track.as_path())?).map_err(decoder_error)?;
        let length = decoder.total_duration();
        if from != TrackPosition::START {
            decoder.try_seek(from.from_start()).map_err(|_| AudioError::Unsupported)?;
        }
        Ok(Opened { decoder, length, at: from })
    }

    /// Lets it sound on `sink` at `volume`, paused or playing, its samples passing `tap`.
    fn play_on(self, sink: &MixerDeviceSink, tap: &Arc<Tap>, volume: Volume, paused: bool) -> rodio::Player {
        let player = rodio::Player::connect_new(sink.mixer());
        player.set_volume(volume.gain());
        if paused {
            player.pause();
        }
        player.append(Tapped::new(self.decoder, tap.clone()));
        player
    }
}

/// The player's thread: the session and the orders that change it.
struct Worker {
    shared: Arc<Mutex<Shared>>,
    tap: Arc<Tap>,
    /// The sending end of its own channel, for the devices' error callbacks.
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    session: Option<Session>,
    volume: Volume,
    /// The devices opened so far.
    outputs: u64,
    /// The last order carried out.
    done: u64,
}

impl Worker {
    fn new(shared: Arc<Mutex<Shared>>, tap: Arc<Tap>, tx: Sender<Msg>, rx: Receiver<Msg>) -> Worker {
        let volume = lock(&shared).volume;
        Worker { shared, tap, tx, rx, session: None, volume, outputs: 0, done: 0 }
    }

    /// Takes messages for as long as the program runs; while a track plays it also looks at it every [`TICK`].
    fn run(mut self) {
        loop {
            let msg = if self.session.is_some() {
                match self.rx.recv_timeout(TICK) {
                    Ok(msg) => Some(msg),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match self.rx.recv() {
                    Ok(msg) => Some(msg),
                    Err(_) => return,
                }
            };
            match msg {
                Some(Msg::Order { serial, order }) => {
                    self.carry_out(order);
                    self.done = serial;
                }
                Some(Msg::DeviceLost { output }) => self.device_lost(output),
                None => {}
            }
            // A track that reached its end leaves the player, and the device is given back.
            if self.session.as_ref().is_some_and(|session| session.player.empty()) {
                self.session = None;
            }
            self.publish();
        }
    }

    fn carry_out(&mut self, order: Order) {
        match order {
            Order::Play(track) => {
                // The old device is closed before the new one opens.
                self.session = None;
                match self.open(&track, TrackPosition::START, false) {
                    Ok(session) => self.session = Some(session),
                    Err(error) => lock(&self.shared).failure = Some(Failure { track, error }),
                }
            }
            Order::Pause => {
                if let Some(session) = &mut self.session {
                    session.player.pause();
                    session.paused = true;
                }
            }
            Order::Resume => {
                if let Some(session) = &mut self.session {
                    session.player.play();
                    session.paused = false;
                }
            }
            Order::Seek(to) => {
                // A track that cannot jump plays on where it is.
                if let Some(session) = &mut self.session
                    && let Ok(opened) = Opened::at(&session.track, to)
                {
                    // The old player ends as it is dropped.
                    session.base = opened.at;
                    session.player = opened.play_on(&session.sink, &self.tap, self.volume, session.paused);
                }
            }
            Order::Stop => self.session = None,
            Order::Volume(volume) => {
                self.volume = volume;
                if let Some(session) = &self.session {
                    session.player.set_volume(volume.gain());
                }
            }
        }
    }

    /// Opens the system's default device and `track` on it, at `from` (from its start where it cannot jump
    /// there), paused or playing.
    fn open(&mut self, track: &LocalPath, from: TrackPosition, paused: bool) -> Result<Session, AudioError> {
        let opened = match Opened::at(track, from) {
            Err(AudioError::Unsupported) if from != TrackPosition::START => Opened::at(track, TrackPosition::START),
            opened => opened,
        }?;
        self.outputs += 1;
        let (output, tx) = (self.outputs, self.tx.clone());
        let mut sink = DeviceSinkBuilder::from_default_device()
            .map_err(device_error)?
            .with_error_callback(move |error| {
                // The errors that end a device; the others (a late buffer) pass.
                if matches!(error.kind(), ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated) {
                    let _ = tx.send(Msg::DeviceLost { output });
                }
            })
            .open_sink_or_fallback()
            .map_err(device_error)?;
        sink.log_on_drop(false);
        let (length, base) = (opened.length, opened.at);
        self.tap.clear();
        let player = opened.play_on(&sink, &self.tap, self.volume, paused);
        Ok(Session { track: track.clone(), length, paused, output, base, player, sink })
    }

    /// The device of output `output` went away: if the session still plays on it, the track goes on at its place
    /// on the system's new default device, looked for a few times as the system takes a moment to name it.
    fn device_lost(&mut self, output: u64) {
        let Some(old) = self.session.take_if(|session| session.output == output) else { return };
        let (track, paused) = (old.track.clone(), old.paused);
        let from = old.position();
        drop(old);
        let mut tries = 0;
        let opened = loop {
            match self.open(&track, from, paused) {
                Err(AudioError::NoDevice) if tries < DEVICE_TRIES => {
                    tries += 1;
                    std::thread::sleep(DEVICE_WAIT);
                }
                opened => break opened,
            }
        };
        match opened {
            Ok(session) => self.session = Some(session),
            Err(error) => lock(&self.shared).failure = Some(Failure { track, error }),
        }
    }

    /// Makes what the session does the state the callers read, unless an order is still on its way.
    fn publish(&self) {
        let state = match &self.session {
            Some(session) => PlayerState::Active(NowPlaying {
                track: session.track.clone(),
                phase: if session.paused { Phase::Paused } else { Phase::Playing },
                length: session.length,
                position: session.position(),
                taken: Instant::now(),
            }),
            None => PlayerState::Idle,
        };
        let mut shared = lock(&self.shared);
        if shared.issued == self.done {
            shared.state = state;
        }
    }
}

fn decoder_error(error: DecoderError) -> AudioError {
    match error {
        DecoderError::IoError(why) => AudioError::Io(why),
        DecoderError::UnrecognizedFormat
        | DecoderError::DecodeError(_)
        | DecoderError::LimitError(_)
        | DecoderError::ResetRequired
        | DecoderError::NoStreams => AudioError::Unsupported,
    }
}

/// Every reason a device cannot be opened means there is none to play on.
fn device_error(_: DeviceSinkError) -> AudioError {
    AudioError::NoDevice
}
