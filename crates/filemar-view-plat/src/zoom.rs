//! How far the platformer view is zoomed (Ctrl+wheel, Ctrl+Plus and Ctrl+Minus; Ctrl+0 goes back). The level's
//! image is always a whole multiple of the screen's pixels, so each step is one multiple more (in: larger pixels)
//! or less (out: smaller pixels, more of the level at once, down to one screen pixel each) than the pixel-size
//! setting gives. Zoomed out, the character can be picked up with the mouse and put down far away. Not saved: the
//! view starts at the setting's size.

use filemar_core::zoom::{ZoomChange, ZoomLevel, ZoomStep};

/// How many steps beyond the setting's size zooming in goes.
const MAX_IN: i32 = 2;

/// Steps of the image's pixel size away from the setting's: more is larger (in), fewer is smaller (out).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LevelZoom {
    steps: i32,
}

impl LevelZoom {
    /// Screen pixels per image pixel, `standard` being what the pixel-size setting gives (at least 1).
    pub(crate) fn multiple(self, standard: f32) -> f32 {
        (standard + self.steps as f32).clamp(1.0, standard + MAX_IN as f32)
    }

    /// The zoom after `change` with the setting's `standard` multiple; `None` where nothing changes (the end of the
    /// range, or the setting's size already).
    pub(crate) fn changed(self, change: ZoomChange, standard: f32) -> Option<LevelZoom> {
        let steps = match change {
            ZoomChange::Step(ZoomStep::In) => self.steps + 1,
            ZoomChange::Step(ZoomStep::Out) => self.steps - 1,
            ZoomChange::Reset => 0,
        };
        let next = LevelZoom { steps: steps.clamp(1 - standard as i32, MAX_IN) };
        (next != self).then_some(next)
    }

    /// The size against the setting's, in percent.
    pub(crate) fn level(self, standard: f32) -> ZoomLevel {
        ZoomLevel::of(self.multiple(standard), standard)
    }
}
