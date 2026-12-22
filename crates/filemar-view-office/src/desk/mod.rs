//! What stands on the desk and goes by the clock ([`Desk`]): the kitchen timer with its winding key and the card that
//! says what it runs for ([`timer`]), the clock [`radio`], and a glass of [`water`]. What they show comes from the [`clockwork`].

mod radio;
mod timer;
mod water;

use crate::clockwork;
use filemar_ui_base::anim::Motion;
use filemar_ui_base::geom::V2;
use gpui::space::{Object, Sheet};
use gpui::{AnyElement, App, px, size};
use std::time::Duration;
pub(crate) use timer::{Grip, TIMER};

/// How the things on the desk stand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DeskLook {
    dial: timer::Dial,
    water: water::GlassLook,
    radio: Sheet,
    card: Sheet,
}

impl PartialEq for DeskLook {
    fn eq(&self, other: &DeskLook) -> bool {
        self.dial == other.dial
            && self.water == other.water
            && self.radio.id() == other.radio.id()
            && self.card.id() == other.card.id()
    }
}

impl DeskLook {
    /// How the timer's upper half is turned.
    pub(crate) fn dial(&self) -> timer::Dial {
        self.dial
    }

    /// The radio's display.
    pub(crate) fn display(&self) -> Object {
        radio::display(self.radio)
    }

    pub(crate) fn glass(&self) -> [Object; 3] {
        self.water.objects()
    }

    pub(crate) fn card(&self) -> Object {
        timer::card(self.card)
    }
}

/// Whether the user is close enough to a thing to use what is on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    Close,
    Far,
}

#[derive(Default)]
pub(crate) struct Desk {
    /// Made with the first frame.
    sheets: Option<(Sheet, Sheet)>,
}

impl Desk {
    fn sheets(&mut self) -> (Sheet, Sheet) {
        let sheet = |extent: V2| Sheet::new(size(px(extent.x), px(extent.y))).expect("the sheet has an area");
        *self.sheets.get_or_insert_with(|| (sheet(radio::PIXELS), sheet(timer::CARD_PIXELS)))
    }

    pub(crate) fn look(&mut self, motion: Motion, cx: &App) -> DeskLook {
        let (radio, card) = self.sheets();
        DeskLook { dial: timer::Dial::now(cx), water: water::GlassLook::now(motion, cx), radio, card }
    }

    /// What is on the sheets; the card of the timer can be used from `card`.
    pub(crate) fn elements(&mut self, card: Reach, cx: &App) -> [(Sheet, AnyElement); 2] {
        let (radio_sheet, card_sheet) = self.sheets();
        [(radio_sheet, radio::element(cx)), (card_sheet, timer::card_element(card, cx))]
    }

    /// How long everything stays as it looks now.
    pub(crate) fn lasts(motion: Motion, cx: &App) -> Duration {
        const SECOND: Duration = Duration::from_secs(1);
        if clockwork::announcement(cx).is_some_and(|call| radio::blinks(&call)) {
            return radio::BLINK;
        }
        let clocks = if clockwork::timer(cx).is_running() { SECOND } else { radio::minute_lasts() };
        water::lasts(motion, cx).map_or(clocks, |glass| glass.min(clocks))
    }
}
