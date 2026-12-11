//! The waveforms of the audio view ([`Waves`]): the loudness over its length of the track in the player and of
//! the track the pointer rests on, kept for the last few tracks. A waveform is made by a worker (decoding the
//! whole file once, then read from the cache on disk), which answers with [`WaveMsg`]: one worker at a time for
//! the tracks the pointer rests on, and one more for the track in the player ([`WaveFor`]), so a long file under
//! the pointer does not hold up the waveform of what plays. Which track the pointer rests on, and since when, is
//! kept here too ([`Waves::rested`]).

use crate::model::TrackKey;
use filemar_audio::AudioError;
use filemar_audio::waveform::{Waveform, WaveformCache};
use filemar_view::view_cx::ViewMut;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// How long the pointer is over a tile before its track's waveform is made.
const REST: Duration = Duration::from_millis(150);
/// The tracks whose waveforms are kept, the last asked ones.
const MOST_WAVES: usize = 64;

/// A worker's answer: the waveform of a track, or why there is none.
pub(crate) struct WaveMsg {
    key: TrackKey,
    wave: Result<Waveform, AudioError>,
}

/// What a waveform is wanted for, which decides how many workers may run for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WaveFor {
    /// The track in the player.
    Player,
    /// The track the pointer rests on.
    Pointer,
}

impl WaveFor {
    /// The jobs that may run at once when one more is wanted for this.
    fn most_jobs(self) -> usize {
        match self {
            WaveFor::Player => 2,
            WaveFor::Pointer => 1,
        }
    }
}

/// The track the pointer is over, and since when ([`filemar_ui_base::anim::now`]).
struct Hover {
    key: TrackKey,
    since: f64,
}

#[derive(Default)]
pub(crate) struct Waves {
    /// The waveforms asked so far, the newest last; `None`: the track has none (a file the decoder does not
    /// read).
    kept: Vec<(TrackKey, Option<Arc<Waveform>>)>,
    /// The tracks the jobs work on.
    running: Vec<TrackKey>,
    hover: Option<Hover>,
}

impl Waves {
    /// The pointer is over track `key` (`None`: over no track) in a paint at time `now`: whether it has rested
    /// there for [`REST`]; until then the list repaints when it has.
    pub(crate) fn rested(&mut self, vcx: &mut ViewMut<'_>, key: Option<&TrackKey>, now: f64) -> bool {
        let Some(key) = key else {
            self.hover = None;
            return false;
        };
        let since = match &self.hover {
            Some(hover) if hover.key == *key => hover.since,
            _ => now,
        };
        self.hover = Some(Hover { key: key.clone(), since });
        let rested = Duration::try_from_secs_f64(now - since).unwrap_or_default();
        if rested < REST {
            vcx.repaint_after(REST - rested);
        }
        rested >= REST
    }

    /// The waveform of track `key`, if it is made; else it is made, unless as many jobs run as `wanted` allows
    /// (the paint after a job's end asks again).
    pub(crate) fn get(&mut self, vcx: &ViewMut<'_>, key: &TrackKey, wanted: WaveFor) -> Option<Arc<Waveform>> {
        if let Some((_, wave)) = self.kept.iter().find(|(k, _)| k == key) {
            return wave.clone();
        }
        if !self.running.contains(key) && self.running.len() < wanted.most_jobs() {
            let (send, job) = (vcx.core.view_sender(crate::ID), key.clone());
            let started = filemar_ui_base::worker::detach("audio-waveform", move || {
                let wave = WaveformCache::waveform(cache(), &job.path);
                send.send(WaveMsg { key: job, wave });
            });
            if started {
                self.running.push(key.clone());
            } else {
                // No thread: the track stays without a waveform instead of being asked for with every paint.
                self.put(key.clone(), None);
            }
        }
        None
    }

    /// Takes a worker's answer; the list repaints.
    pub(crate) fn take(&mut self, vcx: &mut ViewMut<'_>, msg: WaveMsg) {
        self.running.retain(|key| *key != msg.key);
        self.put(msg.key, msg.wave.ok().map(Arc::new));
        vcx.notify();
    }

    fn put(&mut self, key: TrackKey, wave: Option<Arc<Waveform>>) {
        self.kept.retain(|(k, _)| *k != key);
        self.kept.push((key, wave));
        if self.kept.len() > MOST_WAVES {
            self.kept.remove(0);
        }
    }

    /// The view or its folder is left: the pointer rests on nothing.
    pub(crate) fn left(&mut self) {
        self.hover = None;
    }
}

/// The waveforms on disk; `None` when their folder cannot be made. Process-wide: every tab's audio view reads and
/// writes the same folder.
fn cache() -> Option<&'static WaveformCache> {
    static CACHE: OnceLock<Option<WaveformCache>> = OnceLock::new();
    CACHE.get_or_init(WaveformCache::open).as_ref()
}
