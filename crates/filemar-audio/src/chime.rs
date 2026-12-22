//! Short signals that come from no file ([`Chime`]). They sound over what the player plays, each on a thread of its own
//! that ends with it; without a device nothing is heard.

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, Player};
use std::f32::consts::TAU;
use std::num::{NonZeroU16, NonZeroU32};

const RATE: NonZeroU32 = NonZeroU32::new(44_100).expect("the rate is not 0");
const MONO: NonZeroU16 = NonZeroU16::MIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chime {
    /// The bell of a kitchen timer.
    KitchenBell,
    /// The beeps of an alarm clock.
    Alarm,
    /// Something small clicks.
    Click,
}

/// One tone that fades away.
struct Tone {
    /// When it starts, in seconds.
    start: f32,
    /// How long until it can no longer be heard, in seconds.
    length: f32,
    /// Vibrations per second.
    pitch: f32,
    strength: f32,
}

impl Chime {
    fn tones(self) -> Vec<Tone> {
        match self {
            Chime::KitchenBell => {
                /// The strokes of the clapper, how far apart they are, and how long the bell rings after one.
                const STROKES: usize = 22;
                const STEP: f32 = 0.055;
                const RING: f32 = 0.5;
                /// The bell's partial tones and their strength.
                const PARTIALS: [(f32, f32); 3] = [(2350.0, 0.09), (3870.0, 0.05), (5620.0, 0.025)];
                let stroke = |stroke: usize| {
                    PARTIALS.map(|(pitch, strength)| Tone {
                        start: stroke as f32 * STEP,
                        length: RING,
                        pitch,
                        strength,
                    })
                };
                (0..STROKES).flat_map(stroke).collect()
            }
            Chime::Alarm => {
                const BEEPS: usize = 4;
                const STEP: f32 = 0.18;
                let beep = |beep: usize| Tone { start: beep as f32 * STEP, length: 0.1, pitch: 980.0, strength: 0.14 };
                (0..BEEPS).map(beep).collect()
            }
            Chime::Click => vec![Tone { start: 0.0, length: 0.025, pitch: 1900.0, strength: 0.2 }],
        }
    }

    fn samples(self) -> Vec<f32> {
        /// How often a tone falls to a third until it ends.
        const FADE: f32 = 6.0;
        let rate = RATE.get() as f32;
        let tones = self.tones();
        let length = tones.iter().map(|tone| tone.start + tone.length).fold(0.0, f32::max);
        let mut samples = vec![0.0; (length * rate) as usize + 1];
        for tone in tones {
            let from = (tone.start * rate) as usize;
            for (index, sample) in samples[from..].iter_mut().take((tone.length * rate) as usize).enumerate() {
                let time = index as f32 / rate;
                *sample += tone.strength * (-FADE * time / tone.length).exp() * (TAU * tone.pitch * time).sin();
            }
        }
        samples
    }

    /// Lets it sound. Returns at once.
    pub fn play(self) {
        // Without a thread it stays silent.
        let _ = std::thread::Builder::new().name("audio-chime".into()).spawn(move || {
            let Ok(sink) = DeviceSinkBuilder::open_default_sink() else { return };
            let player = Player::connect_new(sink.mixer());
            player.append(SamplesBuffer::new(MONO, RATE, self.samples()));
            player.sleep_until_end();
        });
    }
}
