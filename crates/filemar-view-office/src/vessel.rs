//! What is heard of the vessels on the desk ([`Vessel`]): they are filled, drunk from, and put down again.

use crate::clockwork;
use crate::desk::SIP;
use crate::model::Draught;
use filemar_audio::sound::Sound;
use gpui::{App, Task};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Vessel {
    Glass,
    Cup,
}

impl Vessel {
    fn filled_sound(self) -> Sound {
        match self {
            Vessel::Glass => Sound::PourWater,
            Vessel::Cup => Sound::PourCoffee,
        }
    }

    fn put_down_sound(self) -> Sound {
        match self {
            Vessel::Glass => Sound::GlassDown,
            Vessel::Cup => Sound::CupDown,
        }
    }

    /// Lets a draught be heard. The task ends once the vessel is back on the desk; dropped before, that is not heard.
    pub(crate) fn hear(self, draught: Draught, cx: &App) -> Task<()> {
        match draught {
            Draught::Filling => {
                clockwork::play(self.filled_sound(), cx);
                Task::ready(())
            }
            Draught::Sip => {
                clockwork::play(Sound::Sip, cx);
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(SIP).await;
                    cx.update(|cx| clockwork::play(self.put_down_sound(), cx));
                })
            }
        }
    }
}
