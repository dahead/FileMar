//! How loud what sounds just now is from the low to the high notes ([`Spectrum`]). The player's track passes a
//! [`Tapped`] source on its way to the device, which leaves the last samples in a [`Tap`]; a view takes them as a
//! [`Sounding`] and asks it for a spectrum with as many bars as it has room for. The sound is taken before the
//! volume, so a quiet player shows the same spectrum as a loud one. The device's thread writes the tap and must
//! never wait, so the tap is made of atomics: a reader may catch a few samples of the next round, which no eye
//! sees.

use rodio::source::SeekError;
use rodio::{ChannelCount, Sample, SampleRate, Source};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The samples a spectrum is made of: about a tenth of a second, enough to tell low notes apart.
const SAMPLES: usize = 4096;
/// The lowest and the highest note shown, in hertz.
const LOWEST: f32 = 40.0;
const HIGHEST: f32 = 16_000.0;
/// The loudness of an empty and of a full bar, in decibels of the loudest tone a file can hold.
const EMPTY_DB: f32 = -66.0;
const FULL_DB: f32 = -18.0;
/// Music gets weaker towards the high notes: they are lifted by this much per octave, around [`LIFT_AROUND`] hertz.
const LIFT_DB: f32 = 3.0;
const LIFT_AROUND: f32 = 1000.0;

/// The last samples on their way to the device, all channels mixed into one.
pub(crate) struct Tap {
    /// The samples' bits; `at` is the oldest one, written next.
    samples: Box<[AtomicU32]>,
    at: AtomicUsize,
    /// Samples per second.
    rate: AtomicU32,
}

impl Tap {
    pub(crate) fn new() -> Tap {
        Tap {
            samples: (0..SAMPLES).map(|_| AtomicU32::new(0)).collect(),
            at: AtomicUsize::new(0),
            rate: AtomicU32::new(0),
        }
    }

    fn put(&self, sample: f32, rate: SampleRate) {
        let at = self.at.load(Ordering::Relaxed);
        self.samples[at].store(sample.to_bits(), Ordering::Relaxed);
        self.rate.store(rate.get(), Ordering::Relaxed);
        self.at.store((at + 1) % SAMPLES, Ordering::Release);
    }

    /// Forgets what sounded.
    pub(crate) fn clear(&self) {
        for sample in &self.samples {
            sample.store(0, Ordering::Relaxed);
        }
    }

    pub(crate) fn sounding(&self) -> Sounding {
        let at = self.at.load(Ordering::Acquire);
        let (newer, older) = self.samples.split_at(at);
        let samples = older.iter().chain(newer).map(|sample| f32::from_bits(sample.load(Ordering::Relaxed))).collect();
        Sounding(Some(Heard { samples, rate: self.rate.load(Ordering::Relaxed) as f32 }))
    }
}

/// A track that leaves its samples in a [`Tap`] as the device takes them.
pub(crate) struct Tapped<S> {
    source: S,
    tap: Arc<Tap>,
    /// The channels of the frame being taken, those taken of it, and their sum.
    channels: ChannelCount,
    taken: u16,
    sum: f32,
}

impl<S: Source> Tapped<S> {
    pub(crate) fn new(source: S, tap: Arc<Tap>) -> Tapped<S> {
        let channels = source.channels();
        Tapped { source, tap, channels, taken: 0, sum: 0.0 }
    }
}

impl<S: Source> Iterator for Tapped<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        if self.taken == 0 {
            // A file may change its channels between two frames.
            self.channels = self.source.channels();
        }
        let sample = self.source.next()?;
        self.sum += sample;
        self.taken += 1;
        if self.taken >= self.channels.get() {
            self.tap.put(self.sum / f32::from(self.taken), self.source.sample_rate());
            (self.taken, self.sum) = (0, 0.0);
        }
        Some(sample)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.source.size_hint()
    }
}

impl<S: Source> Source for Tapped<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.source.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.source.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }

    fn try_seek(&mut self, to: Duration) -> Result<(), SeekError> {
        self.source.try_seek(to)?;
        (self.taken, self.sum) = (0, 0.0);
        Ok(())
    }
}

/// The samples of a playing track, [`SAMPLES`] of them.
struct Heard {
    samples: Vec<f32>,
    /// Samples per second.
    rate: f32,
}

/// What sounds just now: the last samples of the playing track, or nothing.
pub struct Sounding(Option<Heard>);

impl Sounding {
    /// Nothing sounds.
    pub(crate) const SILENCE: Sounding = Sounding(None);

    /// The spectrum in `bars` bars, each as many notes wide as the others.
    pub fn spectrum(&self, bars: usize) -> Spectrum {
        match &self.0 {
            Some(heard) if heard.rate > 0.0 => heard.spectrum(bars),
            Some(_) | None => Spectrum(vec![0.0; bars].into()),
        }
    }
}

impl Heard {
    fn spectrum(&self, bars: usize) -> Spectrum {
        let tones = Transform::shared().tones(&self.samples);
        // The place of a frequency among the tones, which reach up to half the sample rate.
        let place = |hertz: f32| (hertz * SAMPLES as f32 / self.rate).min((tones.len() - 1) as f32);
        let edge = |bar: usize| LOWEST * (HIGHEST / LOWEST).powf(bar as f32 / bars as f32);
        let levels = (0..bars).map(|bar| {
            let (low, high) = (edge(bar), edge(bar + 1));
            let middle = (low * high).sqrt();
            if middle >= self.rate / 2.0 {
                return 0.0;
            }
            // A bar of low notes is narrower than the step between two tones: it reads between them. A wide one
            // shows its loudest tone.
            let at = place(middle);
            let below = tones[at as usize];
            let above = tones[(at as usize + 1).min(tones.len() - 1)];
            let between = below + (above - below) * at.fract();
            let (first, end) = (place(low).ceil() as usize, place(high).ceil() as usize);
            let loudest = tones[first.min(end)..end].iter().copied().fold(between, f32::max);
            let db = 20.0 * loudest.max(f32::MIN_POSITIVE).log10() + LIFT_DB * (middle / LIFT_AROUND).log2();
            ((db - EMPTY_DB) / (FULL_DB - EMPTY_DB)).clamp(0.0, 1.0)
        });
        Spectrum(levels.collect())
    }
}

/// How loud a sound is from the low to the high notes, in bars.
#[derive(Clone, Debug, PartialEq)]
pub struct Spectrum(Box<[f32]>);

impl Spectrum {
    /// The bars from the lowest to the highest notes, each from 0 (nothing to hear) to 1.
    pub fn levels(&self) -> &[f32] {
        &self.0
    }
}

/// The Fourier transform of [`SAMPLES`] samples, planned once for the program.
struct Transform {
    fft: Arc<dyn Fft<f32>>,
    /// Fades the samples in and out (a Hann window), so the cut ends do not sound as tones of their own.
    window: Box<[f32]>,
}

impl Transform {
    fn shared() -> &'static Transform {
        static SHARED: OnceLock<Transform> = OnceLock::new();
        SHARED.get_or_init(|| Transform {
            fft: FftPlanner::new().plan_fft_forward(SAMPLES),
            window: (0..SAMPLES).map(|i| 0.5 - 0.5 * (TAU * i as f32 / SAMPLES as f32).cos()).collect(),
        })
    }

    /// The loudness of every tone in `samples`, from 0 hertz to half the sample rate; 1 is the loudest a file holds.
    fn tones(&self, samples: &[f32]) -> Vec<f32> {
        let mut buffer: Vec<Complex<f32>> =
            samples.iter().zip(&self.window).map(|(sample, fade)| Complex::new(sample * fade, 0.0)).collect();
        self.fft.process(&mut buffer);
        // A tone's strength is split between its two mirrored halves, and the window takes half of the rest.
        let whole = SAMPLES as f32 / 4.0;
        buffer[..SAMPLES / 2].iter().map(|tone| tone.norm() / whole).collect()
    }
}
