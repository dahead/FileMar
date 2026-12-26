//! How one page takes the place of another when the user goes somewhere: both move the same way, against the
//! direction gone, while the old one fades out and then the new one fades in ([`PageTurn`]). The old page is a
//! picture kept from the last frame it was on the screen, so whatever painted it may already show something else.
//! What stands around the pages only fades with them ([`PageFade`]).

use crate::anim::{self, Motion};
use crate::theme::metrics;
use filemar_core::navigation::Heading;
use gpui::{App, PaintedPart, Painting, Window, point, px};
use std::rc::Rc;

/// How far a page turn is, as a share (0…1) of its time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Progress(f32);

impl Progress {
    /// The old page is gone after this share of the turn, and the new one begins to show at the rest of it, so
    /// both are seen, faintly, in the middle third.
    const FADE: f32 = 2.0 / 3.0;

    /// The turn that began at `start`, at the animation clock's time `now`.
    fn at(start: f64, now: f64) -> Progress {
        Progress((((now - start) / metrics::PAGE_TURN.as_secs_f64()) as f32).clamp(0.0, 1.0))
    }

    fn is_done(self) -> bool {
        self.0 >= 1.0
    }

    /// How visible the page that goes is.
    fn leaving(self) -> f32 {
        (1.0 - self.0 / Self::FADE).max(0.0)
    }

    /// How visible the page that comes is.
    fn coming(self) -> f32 {
        ((self.0 - (1.0 - Self::FADE)) / Self::FADE).max(0.0)
    }

    /// The share of the way done: fast at first, then slower.
    fn way(self) -> f32 {
        1.0 - (1.0 - self.0).powi(3)
    }
}

/// How visible what belongs to the old and to the new page is, for the texts around the pages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageFade {
    /// No page turns: only the new one is there.
    Still,
    /// The old page still stands, as the new one has nothing to show yet.
    Held,
    /// The pages turn since this time of the animation clock.
    Turning { start: f64 },
}

impl PageFade {
    /// How visible (0…1) what goes with the old page is now.
    pub fn leaving(self) -> f32 {
        match self {
            PageFade::Still => 0.0,
            PageFade::Held => 1.0,
            PageFade::Turning { start } => Progress::at(start, anim::now()).leaving(),
        }
    }

    /// How visible (0…1) what comes with the new page is now.
    pub fn coming(self) -> f32 {
        match self {
            PageFade::Still => 1.0,
            PageFade::Held => 0.0,
            PageFade::Turning { start } => Progress::at(start, anim::now()).coming(),
        }
    }

    /// Asks for the next frame while the fade goes on (called by what shows it).
    pub fn follow(self, window: &mut Window, cx: &mut App) {
        let goes_on = match self {
            PageFade::Still => false,
            PageFade::Held => true,
            PageFade::Turning { start } => !Progress::at(start, anim::now()).is_done(),
        };
        if goes_on {
            anim::request_frame(window, cx);
        }
    }
}

/// Whether the new page has something to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageContent {
    /// Its content still has to arrive.
    Awaited,
    There,
}

#[derive(Default)]
enum Stage {
    #[default]
    Still,
    /// The user went somewhere; the next paint keeps the old page's picture.
    Asked(Heading),
    /// The old page stands until the new one has content, for [`metrics::PAGE_HOLD`] at most.
    Held {
        heading: Heading,
        old: Rc<Painting>,
        since: f64,
    },
    Turning {
        heading: Heading,
        old: Rc<Painting>,
        start: f64,
    },
}

/// The turning of the pages in one place of a window.
#[derive(Default)]
pub struct PageTurn {
    stage: Stage,
    /// Where the last frame holds the page.
    shown: Option<PaintedPart>,
}

impl PageTurn {
    /// From the next paint on another page is shown, reached by going `heading`. Without decorative transitions it is
    /// there at once.
    pub fn turn(&mut self, heading: Heading, motion: Motion) {
        self.stage = if motion.transitions_off() { Stage::Still } else { Stage::Asked(heading) };
    }

    /// How visible the texts around the pages are.
    pub fn fade(&self) -> PageFade {
        match self.stage {
            Stage::Still => PageFade::Still,
            Stage::Asked(_) | Stage::Held { .. } => PageFade::Held,
            Stage::Turning { start, .. } => PageFade::Turning { start },
        }
    }

    /// The page as this paint shows it; asks for the next frame while it moves. A page that was not on the screen in
    /// the last frame does not turn: the user did not see it go.
    pub fn frame(&mut self, content: PageContent, window: &mut Window, cx: &mut App) -> PageFrame {
        let now = anim::now();
        self.stage = match std::mem::take(&mut self.stage) {
            Stage::Asked(heading) => match self.shown.as_ref().and_then(|part| window.keep_painting(part)) {
                Some(old) => Stage::Held { heading, old: Rc::new(old), since: now },
                None => Stage::Still,
            },
            stage => stage,
        };
        self.stage = match std::mem::take(&mut self.stage) {
            Stage::Held { heading, old, since }
                if content == PageContent::There || now - since >= metrics::PAGE_HOLD.as_secs_f64() =>
            {
                Stage::Turning { heading, old, start: now }
            }
            Stage::Turning { start, .. } if Progress::at(start, now).is_done() => Stage::Still,
            stage => stage,
        };
        let frame = match &self.stage {
            Stage::Still | Stage::Asked(_) => return PageFrame(None),
            Stage::Held { heading, old, .. } => {
                Turning { heading: *heading, old: old.clone(), progress: Progress(0.0) }
            }
            Stage::Turning { heading, old, start } => {
                Turning { heading: *heading, old: old.clone(), progress: Progress::at(*start, now) }
            }
        };
        anim::request_frame(window, cx);
        PageFrame(Some(frame))
    }

    /// The page was painted at `part` of the frame ([`PageFrame::paint`]).
    pub fn painted(&mut self, part: Option<PaintedPart>) {
        self.shown = part;
    }
}

struct Turning {
    heading: Heading,
    old: Rc<Painting>,
    progress: Progress,
}

/// The page in one paint: at rest, or turning.
pub struct PageFrame(Option<Turning>);

impl PageFrame {
    /// Paints the old page and, with `page`, the new one, each where it is by now, within the clip in effect; tells
    /// where, for [`PageTurn::painted`]. The new page is laid out and answers the pointer where it comes to rest.
    pub fn paint<R>(self, window: &mut Window, page: impl FnOnce(&mut Window) -> R) -> (R, Option<PaintedPart>) {
        window.capture_painted(|window| {
            let Some(Turning { heading, old, progress }) = self.0 else { return page(window) };
            // Deeper, the pages move to the left: the new one comes from the right.
            let side = match heading {
                Heading::Deeper => 1.0,
                Heading::Back => -1.0,
            };
            let travel = side * metrics::PAGE_TURN_TRAVEL;
            let leaving = progress.leaving();
            if leaving > 0.0 {
                let offset = point(px(-travel * progress.way()), px(0.0));
                window.with_painted_offset(offset, |window| {
                    window.with_element_opacity(Some(leaving), |window| window.paint_painting(&old));
                });
            }
            let offset = point(px(travel * (1.0 - progress.way())), px(0.0));
            window.with_painted_offset(offset, |window| window.with_element_opacity(Some(progress.coming()), page))
        })
    }
}
