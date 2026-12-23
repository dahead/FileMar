//! What is heard when a furnishing is put down where the user placed it.

use crate::model::Furnishing;
use filemar_audio::sound::Sound;

impl Furnishing {
    pub(crate) fn put_down_sound(self) -> Sound {
        match self {
            Furnishing::Monitor | Furnishing::Tower | Furnishing::DeskLamp | Furnishing::Plant => Sound::HeavyDown,
            Furnishing::Keyboard | Furnishing::Mouse | Furnishing::Timer | Furnishing::Radio => Sound::LightDown,
            Furnishing::TearCalendar | Furnishing::TapeMeasure | Furnishing::Basket => Sound::LightDown,
            Furnishing::FirstFrame | Furnishing::SecondFrame | Furnishing::ThirdFrame => Sound::LightDown,
            Furnishing::StickyPad => Sound::Paper,
            Furnishing::Cup => Sound::CupDown,
            Furnishing::Water => Sound::GlassDown,
            Furnishing::Glasses => Sound::SpectaclesDown,
            Furnishing::WallCalendar => Sound::Paper,
            Furnishing::Pinboard | Furnishing::WallClock | Furnishing::SeasonsPicture => Sound::HungUp,
        }
    }
}
