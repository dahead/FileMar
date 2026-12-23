//! Short sounds that come from no file ([`Sound`]): they are computed from tones and noise. They are heard over what the
//! player plays, each on a thread of its own that ends with it; without a device nothing is heard.

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, Player};
use std::f32::consts::{PI, TAU};
use std::hash::{BuildHasher as _, RandomState};
use std::num::{NonZeroU16, NonZeroU32};

const RATE: NonZeroU32 = NonZeroU32::new(44_100).expect("the rate is not 0");
const MONO: NonZeroU16 = NonZeroU16::MIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// The bell of a kitchen timer.
    KitchenBell,
    /// The soft chime of an alarm clock.
    Alarm,
    /// Something small clicks.
    Click,
    /// A sheet of paper is taken or turned.
    Paper,
    /// A pin is stuck into cork.
    Pin,
    /// A light switch tips over.
    Switch,
    /// Someone sips a drink.
    Sip,
    /// A sheet is crumpled and falls into a basket.
    Crumple,
    /// The steel tape of a tape measure is pulled out.
    TapeOut,
    /// It snaps back into its case.
    TapeBack,
}

/// When something is heard, in seconds.
#[derive(Clone, Copy)]
struct Span {
    start: f32,
    /// How long until it can no longer be heard.
    length: f32,
}

/// How the loudness goes on over a span.
#[derive(Clone, Copy)]
enum Course {
    /// Loud at once, then it fades away.
    Struck,
    /// It gets louder and fades again.
    Swelling,
}

impl Course {
    /// The loudness (0 to 1) at the part `at` (0 to 1) of the span.
    fn loudness(self, at: f32) -> f32 {
        /// How often a struck sound falls to a third until it ends.
        const FADE: f32 = 6.0;
        match self {
            Course::Struck => (-FADE * at).exp(),
            Course::Swelling => (at * PI).sin().powi(2),
        }
    }
}

/// How noise is made up.
#[derive(Clone, Copy)]
enum Grain {
    /// It flows evenly, like air.
    Even,
    /// It consists of many small cracks, like paper.
    Cracks,
}

/// What a sound is put together from.
enum Part {
    Tone {
        span: Span,
        course: Course,
        /// Vibrations per second.
        pitch: f32,
        strength: f32,
    },
    Noise {
        span: Span,
        course: Course,
        grain: Grain,
        /// The lowest and the highest vibrations per second that are heard well.
        band: (f32, f32),
        /// The loudest sample.
        strength: f32,
    },
}

/// Chance for noise, another one for every sound played, so that no two sheets rustle alike.
struct Chance(u64);

impl Chance {
    fn new() -> Chance {
        // Never 0, from which there is no way on.
        Chance(RandomState::new().hash_one(0) | 1)
    }

    /// A number from -1 to 1.
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1 << 23) as f32 - 1.0
    }
}

impl Part {
    fn tone(start: f32, length: f32, pitch: f32, strength: f32) -> Part {
        Part::Tone { span: Span { start, length }, course: Course::Struck, pitch, strength }
    }

    fn noise(start: f32, length: f32, band: (f32, f32), strength: f32) -> Part {
        Part::Noise { span: Span { start, length }, course: Course::Struck, grain: Grain::Even, band, strength }
    }

    fn breath(start: f32, length: f32, band: (f32, f32), strength: f32) -> Part {
        Part::Noise { span: Span { start, length }, course: Course::Swelling, grain: Grain::Even, band, strength }
    }

    fn rustle(start: f32, length: f32, band: (f32, f32), strength: f32) -> Part {
        Part::Noise { span: Span { start, length }, course: Course::Swelling, grain: Grain::Cracks, band, strength }
    }

    fn span(&self) -> Span {
        match self {
            Part::Tone { span, .. } | Part::Noise { span, .. } => *span,
        }
    }

    /// Its samples from the start of its span.
    fn samples(&self, chance: &mut Chance) -> Vec<f32> {
        let rate = RATE.get() as f32;
        let count = (self.span().length * rate) as usize;
        let part_of = |index: usize| index as f32 / count as f32;
        match self {
            Part::Tone { course, pitch, strength, .. } => (0..count)
                .map(|index| strength * course.loudness(part_of(index)) * (TAU * pitch * index as f32 / rate).sin())
                .collect(),
            Part::Noise { course, grain, band, strength, .. } => {
                let mut noise = grain.noise(count, chance);
                keep_band(&mut noise, *band);
                noise.iter_mut().enumerate().for_each(|(index, sample)| *sample *= course.loudness(part_of(index)));
                let loudest = noise.iter().fold(f32::MIN_POSITIVE, |loudest, sample| loudest.max(sample.abs()));
                noise.iter_mut().for_each(|sample| *sample *= strength / loudest);
                noise
            }
        }
    }
}

impl Grain {
    fn noise(self, count: usize, chance: &mut Chance) -> Vec<f32> {
        /// How long (samples) a crack is heard, and how rare the loud ones are among them.
        const CRACK: usize = 130;
        const RARE: i32 = 5;
        let mut loudness = 1.0;
        (0..count)
            .map(|index| {
                match self {
                    Grain::Even => {}
                    Grain::Cracks if index % CRACK == 0 => loudness = 0.06 + chance.next().abs().powi(RARE),
                    Grain::Cracks => {}
                }
                chance.next() * loudness
            })
            .collect()
    }
}

/// Takes from `samples` what lies below or above the band.
fn keep_band(samples: &mut [f32], (low, high): (f32, f32)) {
    /// Once would leave too much beside the band.
    const TIMES: usize = 2;
    let share = |pitch: f32| 1.0 - (-TAU * pitch / RATE.get() as f32).exp();
    for _ in 0..TIMES {
        let (mut below, mut within) = (0.0, 0.0);
        for sample in samples.iter_mut() {
            below += (*sample - below) * share(low);
            within += (*sample - below - within) * share(high);
            *sample = within;
        }
    }
}

impl Sound {
    fn parts(self) -> Vec<Part> {
        match self {
            Sound::KitchenBell => {
                /// The strokes of the clapper, how far apart they are, and how long the bell rings after one.
                const STROKES: usize = 22;
                const STEP: f32 = 0.055;
                const RING: f32 = 0.5;
                /// The bell's partial tones and their strength.
                const PARTIALS: [(f32, f32); 3] = [(2350.0, 0.09), (3870.0, 0.05), (5620.0, 0.025)];
                let stroke = |stroke: usize| {
                    PARTIALS.map(|(pitch, strength)| Part::tone(stroke as f32 * STEP, RING, pitch, strength))
                };
                (0..STROKES).flat_map(stroke).collect()
            }
            Sound::Alarm => {
                /// A rising chord, struck like the bars of a marimba, and when it is heard.
                const NOTES: [f32; 4] = [523.25, 659.26, 783.99, 1046.5];
                const STEP: f32 = 0.15;
                const TIMES: [f32; 2] = [0.0, 1.15];
                /// The bar's partial tones: how many times as high, how strong and how long they are.
                const PARTIALS: [(f32, f32, f32); 3] = [(1.0, 0.13, 1.4), (3.93, 0.03, 0.4), (9.2, 0.008, 0.12)];
                let bar = |start: f32, note: f32| {
                    PARTIALS.map(|(times, strength, length)| Part::tone(start, length, note * times, strength))
                };
                let chord = |start: f32| {
                    let strokes = NOTES.into_iter().enumerate();
                    strokes.flat_map(move |(index, note)| bar(start + index as f32 * STEP, note))
                };
                TIMES.into_iter().flat_map(chord).collect()
            }
            Sound::Click => vec![Part::tone(0.0, 0.025, 1900.0, 0.2)],
            Sound::Paper => {
                const BAND: (f32, f32) = (1400.0, 7500.0);
                vec![
                    Part::rustle(0.0, 0.13, BAND, 0.1),
                    Part::rustle(0.07, 0.16, BAND, 0.13),
                    // The sheet moves air.
                    Part::breath(0.02, 0.2, (350.0, 1500.0), 0.03),
                ]
            }
            Sound::Pin => vec![
                Part::noise(0.0, 0.02, (1800.0, 6000.0), 0.09),
                Part::noise(0.004, 0.06, (250.0, 1500.0), 0.16),
                Part::tone(0.004, 0.08, 165.0, 0.2),
            ],
            Sound::Switch => vec![
                Part::noise(0.0, 0.014, (1500.0, 7000.0), 0.13),
                Part::tone(0.022, 0.05, 390.0, 0.1),
                Part::noise(0.022, 0.025, (900.0, 5000.0), 0.22),
            ],
            Sound::Sip => vec![
                Part::breath(0.0, 0.34, (1100.0, 3800.0), 0.07),
                Part::rustle(0.06, 0.28, (700.0, 2600.0), 0.06),
                // It goes down.
                Part::tone(0.5, 0.07, 190.0, 0.13),
                Part::tone(0.55, 0.09, 140.0, 0.13),
            ],
            Sound::Crumple => vec![
                Part::rustle(0.0, 0.24, (1000.0, 7000.0), 0.17),
                Part::rustle(0.14, 0.26, (900.0, 6000.0), 0.2),
                Part::rustle(0.3, 0.16, (1200.0, 7000.0), 0.12),
                Part::noise(0.62, 0.09, (180.0, 1100.0), 0.14),
                Part::tone(0.62, 0.1, 118.0, 0.12),
                Part::rustle(0.63, 0.12, (1000.0, 5000.0), 0.05),
            ],
            Sound::TapeOut => vec![
                Part::breath(0.0, 0.42, (1800.0, 6500.0), 0.07),
                Part::rustle(0.0, 0.4, (2500.0, 9000.0), 0.08),
                // The slide locks it.
                Part::noise(0.44, 0.02, (900.0, 5000.0), 0.18),
                Part::tone(0.44, 0.04, 520.0, 0.09),
            ],
            Sound::TapeBack => vec![
                Part::breath(0.0, 0.2, (2200.0, 9000.0), 0.12),
                // The hook hits the case.
                Part::noise(0.155, 0.03, (700.0, 6000.0), 0.24),
                Part::tone(0.155, 0.07, 1450.0, 0.07),
                Part::tone(0.155, 0.09, 310.0, 0.13),
            ],
        }
    }

    fn samples(self) -> Vec<f32> {
        let rate = RATE.get() as f32;
        let mut chance = Chance::new();
        let mut samples = Vec::new();
        for part in self.parts() {
            let from = (part.span().start * rate) as usize;
            let heard = part.samples(&mut chance);
            samples.resize(samples.len().max(from + heard.len()), 0.0);
            samples[from..].iter_mut().zip(heard).for_each(|(sample, more)| *sample += more);
        }
        samples
    }

    /// Lets it be heard. Returns at once.
    pub fn play(self) {
        // Without a thread it stays silent.
        let _ = std::thread::Builder::new().name("audio-sound".into()).spawn(move || {
            let Ok(sink) = DeviceSinkBuilder::open_default_sink() else { return };
            let player = Player::connect_new(sink.mixer());
            player.append(SamplesBuffer::new(MONO, RATE, self.samples()));
            player.sleep_until_end();
        });
    }
}
