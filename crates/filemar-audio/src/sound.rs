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
    /// A light switch on the wall tips over.
    Switch,
    /// The small switch of a lamp on the desk snaps.
    LampSwitch,
    /// A key of a device is pressed and comes up again.
    Key,
    /// A computer is switched on: its button, its short beep, and its fans that begin to turn.
    ComputerOn,
    /// A computer is switched off: its button, and its fans that run down.
    ComputerOff,
    /// Someone sips a drink.
    Sip,
    /// Water runs into a glass until it is full.
    PourWater,
    /// Coffee runs into a cup until it is full.
    PourCoffee,
    /// A glass is put down on a table.
    GlassDown,
    /// A cup is put down on a table.
    CupDown,
    /// Reading glasses are unfolded and put on.
    SpectaclesOn,
    /// They are folded and put down on a table.
    SpectaclesDown,
    /// Leaves brush against each other.
    Leaves,
    /// A pen marks something on paper.
    Pen,
    /// A sheet is crumpled and falls into a basket.
    Crumple,
    /// The steel tape of a tape measure is pulled out.
    TapeOut,
    /// It snaps back into its case.
    TapeBack,
    /// A clockwork is wound up a little: its ratchet clicks a few times.
    Ratchet,
    /// Something light is put down on a table.
    LightDown,
    /// Something heavy is put down.
    HeavyDown,
    /// Something in a frame is hung on a wall.
    HungUp,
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
    /// It is equally loud but for its begin and its end.
    Lasting,
}

impl Course {
    /// The loudness (0 to 1) at the part `at` (0 to 1) of the span.
    fn loudness(self, at: f32) -> f32 {
        /// How often a struck sound falls to a third until it ends.
        const FADE: f32 = 6.0;
        /// The part of a lasting sound in which it begins, and the one in which it ends.
        const RISE: f32 = 0.1;
        const FALL: f32 = 0.2;
        match self {
            Course::Struck => (-FADE * at).exp(),
            Course::Swelling => (at * PI).sin().powi(2),
            Course::Lasting => (at / RISE).min((1.0 - at) / FALL).clamp(0.0, 1.0),
        }
    }
}

/// How high a tone is (vibrations per second); it glides evenly from the first to the last pitch.
#[derive(Clone, Copy)]
struct Pitch {
    from: f32,
    to: f32,
}

impl Pitch {
    fn steady(pitch: f32) -> Pitch {
        Pitch { from: pitch, to: pitch }
    }

    /// The vibrations until `at` (seconds) in a tone of `length`.
    fn vibrations(self, at: f32, length: f32) -> f32 {
        at * (self.from + (self.to - self.from) * at / length / 2.0)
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
        pitch: Pitch,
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
        Part::Tone { span: Span { start, length }, course: Course::Struck, pitch: Pitch::steady(pitch), strength }
    }

    fn glide(start: f32, length: f32, course: Course, (from, to): (f32, f32), strength: f32) -> Part {
        Part::Tone { span: Span { start, length }, course, pitch: Pitch { from, to }, strength }
    }

    fn flow(start: f32, length: f32, band: (f32, f32), strength: f32) -> Part {
        Part::Noise { span: Span { start, length }, course: Course::Lasting, grain: Grain::Even, band, strength }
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
                .map(|index| {
                    strength
                        * course.loudness(part_of(index))
                        * (TAU * pitch.vibrations(index as f32 / rate, self.span().length)).sin()
                })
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

/// Something runs into a vessel, which sounds higher the fuller it gets.
struct Pouring {
    /// How long it takes, in seconds.
    length: f32,
    /// How high the bubbles sound in the empty and in the full vessel, in vibrations per second.
    bubbles: (f32, f32),
    /// The band of the stream's own hiss, and its strength.
    hiss: (f32, f32),
    hiss_strength: f32,
}

impl Pouring {
    fn parts(self, chance: &mut Chance) -> Vec<Part> {
        /// Bubbles per second, how long one is heard, how much its pitch rises meanwhile, and how loud the loudest is.
        const BUBBLES: f32 = 38.0;
        const LENGTH: f32 = 0.05;
        const RISE: f32 = 1.25;
        const STRENGTH: f32 = 0.1;
        /// How far a bubble is off the pitch the vessel gives, as a part of it.
        const OFF: f32 = 0.35;
        let count = (self.length * BUBBLES) as usize;
        let (empty, full) = self.bubbles;
        let mut parts = vec![Part::flow(0.0, self.length, self.hiss, self.hiss_strength)];
        parts.extend((0..count).map(|index| {
            let at = (index as f32 + chance.next().abs()) / count as f32;
            let pitch = (empty + (full - empty) * at) * (1.0 + OFF * chance.next());
            let strength = STRENGTH * chance.next().abs();
            Part::glide(at * (self.length - LENGTH), LENGTH, Course::Struck, (pitch, pitch * RISE), strength)
        }));
        parts
    }
}

impl Sound {
    fn parts(self, chance: &mut Chance) -> Vec<Part> {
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
            Sound::LampSwitch => vec![
                Part::noise(0.0, 0.01, (2500.0, 9000.0), 0.1),
                Part::noise(0.03, 0.018, (1800.0, 8000.0), 0.18),
                Part::tone(0.03, 0.035, 1150.0, 0.07),
                Part::tone(0.03, 0.05, 480.0, 0.05),
            ],
            Sound::Key => vec![
                Part::noise(0.0, 0.016, (900.0, 4500.0), 0.16),
                Part::tone(0.0, 0.035, 620.0, 0.08),
                // It comes up again.
                Part::noise(0.11, 0.012, (1300.0, 6000.0), 0.08),
                Part::tone(0.11, 0.025, 840.0, 0.04),
            ],
            Sound::ComputerOn => vec![
                Part::noise(0.0, 0.02, (700.0, 4500.0), 0.17),
                Part::tone(0.0, 0.05, 300.0, 0.1),
                Part::glide(0.45, 0.12, Course::Lasting, (1000.0, 1000.0), 0.05),
                Part::glide(0.1, 2.3, Course::Swelling, (70.0, 210.0), 0.05),
                Part::breath(0.1, 2.4, (180.0, 1100.0), 0.09),
            ],
            Sound::ComputerOff => vec![
                Part::noise(0.0, 0.02, (700.0, 4500.0), 0.17),
                Part::tone(0.0, 0.05, 260.0, 0.1),
                Part::glide(0.03, 1.5, Course::Struck, (210.0, 60.0), 0.06),
                Part::noise(0.03, 1.5, (150.0, 900.0), 0.09),
            ],
            Sound::PourWater => {
                let water =
                    Pouring { length: 1.7, bubbles: (520.0, 1500.0), hiss: (1200.0, 5500.0), hiss_strength: 0.05 };
                water.parts(chance)
            }
            Sound::PourCoffee => {
                let coffee =
                    Pouring { length: 1.5, bubbles: (300.0, 820.0), hiss: (600.0, 3200.0), hiss_strength: 0.06 };
                coffee.parts(chance)
            }
            Sound::GlassDown => vec![
                Part::noise(0.0, 0.03, (250.0, 1800.0), 0.13),
                Part::tone(0.0, 0.05, 210.0, 0.1),
                Part::tone(0.0, 0.2, 2480.0, 0.045),
                Part::tone(0.0, 0.12, 4350.0, 0.02),
                // The foot comes down flat.
                Part::noise(0.045, 0.02, (300.0, 2200.0), 0.05),
                Part::tone(0.045, 0.12, 2480.0, 0.02),
            ],
            Sound::CupDown => vec![
                Part::noise(0.0, 0.035, (200.0, 1400.0), 0.17),
                Part::tone(0.0, 0.07, 165.0, 0.14),
                Part::tone(0.0, 0.09, 1120.0, 0.05),
                Part::tone(0.0, 0.06, 2750.0, 0.025),
                // The foot comes down flat.
                Part::noise(0.05, 0.02, (250.0, 1600.0), 0.06),
            ],
            Sound::SpectaclesOn => vec![
                // One temple after the other is unfolded.
                Part::noise(0.0, 0.012, (2000.0, 8000.0), 0.08),
                Part::tone(0.0, 0.03, 1700.0, 0.04),
                Part::noise(0.16, 0.012, (2000.0, 8000.0), 0.09),
                Part::tone(0.16, 0.03, 1900.0, 0.04),
                Part::breath(0.26, 0.22, (900.0, 4000.0), 0.03),
            ],
            Sound::SpectaclesDown => vec![
                Part::noise(0.0, 0.012, (2000.0, 8000.0), 0.08),
                Part::tone(0.0, 0.03, 1800.0, 0.04),
                Part::noise(0.13, 0.012, (2000.0, 8000.0), 0.08),
                Part::tone(0.13, 0.03, 1600.0, 0.04),
                // They touch the table, first with one side.
                Part::noise(0.34, 0.025, (500.0, 3500.0), 0.12),
                Part::tone(0.34, 0.05, 340.0, 0.07),
                Part::noise(0.39, 0.02, (600.0, 4000.0), 0.06),
            ],
            Sound::Leaves => vec![
                Part::rustle(0.0, 0.26, (1800.0, 6500.0), 0.05),
                Part::rustle(0.12, 0.3, (1400.0, 5500.0), 0.06),
                Part::breath(0.0, 0.4, (700.0, 2600.0), 0.02),
            ],
            Sound::Pen => vec![
                // One stroke there and one back.
                Part::noise(0.0, 0.008, (1000.0, 5000.0), 0.06),
                Part::breath(0.0, 0.16, (2200.0, 7000.0), 0.08),
                Part::rustle(0.0, 0.16, (2600.0, 8000.0), 0.05),
                Part::noise(0.2, 0.008, (1000.0, 5000.0), 0.05),
                Part::breath(0.2, 0.2, (2600.0, 8000.0), 0.09),
                Part::rustle(0.2, 0.2, (2800.0, 8500.0), 0.05),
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
            Sound::Ratchet => {
                /// The clicks and how far apart they are.
                const CLICKS: usize = 4;
                const STEP: f32 = 0.034;
                let click = |click: usize| {
                    let start = click as f32 * STEP;
                    // The pawl falls into every other tooth a little harder.
                    let strength = if click.is_multiple_of(2) { 1.0 } else { 0.75 };
                    [
                        Part::noise(start, 0.012, (1800.0, 7500.0), 0.13 * strength),
                        Part::tone(start, 0.022, 2300.0, 0.04 * strength),
                        Part::tone(start, 0.03, 760.0, 0.05 * strength),
                    ]
                };
                (0..CLICKS).flat_map(click).collect()
            }
            Sound::LightDown => vec![
                Part::noise(0.0, 0.03, (350.0, 2600.0), 0.15),
                Part::tone(0.0, 0.06, 230.0, 0.12),
                Part::noise(0.055, 0.02, (400.0, 3000.0), 0.06),
            ],
            Sound::HeavyDown => vec![
                Part::noise(0.0, 0.07, (90.0, 900.0), 0.22),
                Part::tone(0.0, 0.16, 82.0, 0.26),
                Part::tone(0.0, 0.09, 150.0, 0.12),
                // The other side comes down.
                Part::noise(0.09, 0.05, (120.0, 1200.0), 0.1),
                Part::tone(0.09, 0.1, 95.0, 0.1),
            ],
            Sound::HungUp => vec![
                // The hook slips over the nail, then the frame meets the wall.
                Part::noise(0.0, 0.012, (2200.0, 8000.0), 0.08),
                Part::tone(0.0, 0.04, 2900.0, 0.03),
                Part::noise(0.1, 0.04, (220.0, 1700.0), 0.16),
                Part::tone(0.1, 0.08, 185.0, 0.14),
                Part::noise(0.17, 0.02, (300.0, 2000.0), 0.06),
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
        /// So long (seconds) it is silent at the end: what the device still holds back when it is closed is never
        /// heard, which is all of a short click.
        const SILENCE: f32 = 0.25;
        let rate = RATE.get() as f32;
        let mut chance = Chance::new();
        let mut samples = Vec::new();
        for part in self.parts(&mut chance) {
            let from = (part.span().start * rate) as usize;
            let heard = part.samples(&mut chance);
            samples.resize(samples.len().max(from + heard.len()), 0.0);
            samples[from..].iter_mut().zip(heard).for_each(|(sample, more)| *sample += more);
        }
        samples.resize(samples.len() + (SILENCE * rate) as usize, 0.0);
        samples
    }

    /// Lets it be heard. Returns at once.
    pub fn play(self) {
        // Without a thread it stays silent.
        let _ = std::thread::Builder::new().name("audio-sound".into()).spawn(move || {
            let Ok(mut sink) = DeviceSinkBuilder::open_default_sink() else { return };
            sink.log_on_drop(false);
            let player = Player::connect_new(sink.mixer());
            player.append(SamplesBuffer::new(MONO, RATE, self.samples()));
            player.sleep_until_end();
        });
    }
}
