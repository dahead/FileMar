//! Zoom (Ctrl+mouse wheel, Ctrl+Plus / Ctrl+Minus): makes the current view larger or smaller in steps of its own
//! icon size (rows and cells grow with the icon), and Ctrl+0 takes it back to the size it starts with
//! ([`ZoomChange`]). The view itself never changes. Where the steps are fixed sizes, the view's size against the one
//! it starts with is its [`ZoomLevel`], shown in percent. The landscape has no icons: zoom
//! moves its camera instead; the timeline scales its lane and cards smoothly. The navigation pane and the preview pane zoom by a factor of their own.

use crate::kinds::ClassicMode;

/// Which way a zoom step goes: larger (in) or smaller (out).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoomStep {
    In,
    Out,
}

/// What a zoom command asks of a view: one step, or back to the size the view starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoomChange {
    Step(ZoomStep),
    Reset,
}

/// How large a view shows its items against the size it starts with, in percent (100: that size). Only views that
/// zoom in fixed steps have one; a view that zooms smoothly or moves a camera names none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ZoomLevel(u32);

impl ZoomLevel {
    /// The level of `size` where the view starts with `standard` (both in the same unit, `standard` above 0).
    pub fn of(size: f32, standard: f32) -> ZoomLevel {
        ZoomLevel((size / standard * 100.0).round() as u32)
    }

    pub fn percent(self) -> u32 {
        self.0
    }
}

/// Icon sizes of the details and list views, one zoom step apart.
const SMALL_SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 96];
/// Icon sizes of the tiles view.
const TILE_SIZES: [u32; 8] = [32, 48, 64, 96, 128, 160, 192, 256];
/// Icon sizes of the medium icons view.
const MEDIUM_SIZES: [u32; 7] = [32, 40, 48, 56, 64, 96, 128];
/// Icon sizes of the large icons view.
const LARGE_SIZES: [u32; 10] = [64, 80, 96, 128, 160, 192, 256, 320, 384, 512];

impl ClassicMode {
    /// Its zoom steps (icon sizes).
    pub fn zoom_steps(self) -> &'static [u32] {
        match self {
            ClassicMode::Details | ClassicMode::List => &SMALL_SIZES,
            ClassicMode::Tiles => &TILE_SIZES,
            ClassicMode::MediumIcons => &MEDIUM_SIZES,
            ClassicMode::LargeIcons => &LARGE_SIZES,
        }
    }

    /// One zoom step from icon size `size`: the new size, or `None` at the end of the range.
    pub fn zoom_step(self, size: u32, zoom: ZoomStep) -> Option<u32> {
        let steps = self.zoom_steps();
        // The step at or above the current size (an older setting may lie between two steps).
        let i = steps.iter().position(|&s| s >= size).unwrap_or(steps.len() - 1);
        match zoom {
            ZoomStep::In => {
                let next = if steps[i] > size { i } else { i + 1 };
                steps.get(next).copied()
            }
            ZoomStep::Out => {
                // Below the smallest step a smaller size still moves up to it only when growing.
                let prev = if steps[i] < size { i } else { i.checked_sub(1)? };
                steps.get(prev).copied()
            }
        }
    }

    /// Icon size `size` after `change`, `standard` being the size the view starts with; `None` where nothing
    /// changes (the end of the range, or the standard size already).
    pub fn zoom_change(self, size: u32, standard: u32, change: ZoomChange) -> Option<u32> {
        match change {
            ZoomChange::Step(step) => self.zoom_step(size, step),
            ZoomChange::Reset => Some(self.clamp_zoom(standard)).filter(|&standard| standard != size),
        }
    }

    /// `size` limited to its zoom range.
    pub fn clamp_zoom(self, size: u32) -> u32 {
        let steps = self.zoom_steps();
        size.clamp(steps[0], steps[steps.len() - 1])
    }
}

/// Zoom factors of the navigation pane and the preview pane (Ctrl+mouse wheel over them), one step apart.
pub(crate) const PANE_ZOOMS: [f32; 9] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5];

/// One zoom step of a pane from factor `zoom`: the new factor, or `None` at the end of the range.
pub fn pane_step(zoom: f32, step: ZoomStep) -> Option<f32> {
    const EPS: f32 = 0.001;
    let last = PANE_ZOOMS.len() - 1;
    // The step at or above the current factor (an edited setting may lie between two steps).
    let i = PANE_ZOOMS.iter().position(|&z| z >= zoom - EPS).unwrap_or(last);
    match step {
        ZoomStep::In => {
            let next = if PANE_ZOOMS[i] > zoom + EPS { i } else { i + 1 };
            PANE_ZOOMS.get(next).copied()
        }
        ZoomStep::Out => {
            let prev = if PANE_ZOOMS[i] < zoom - EPS { i } else { i.checked_sub(1)? };
            PANE_ZOOMS.get(prev).copied()
        }
    }
}

/// A pane's factor `zoom` after `change` (it starts with 1); `None` where nothing changes.
pub fn pane_change(zoom: f32, change: ZoomChange) -> Option<f32> {
    match change {
        ZoomChange::Step(step) => pane_step(zoom, step),
        ZoomChange::Reset => ((zoom - 1.0).abs() > 0.001).then_some(1.0),
    }
}

/// `zoom` limited to the pane range (1 for a value that is no number).
pub(crate) fn pane_clamp(zoom: f32) -> f32 {
    if zoom.is_nan() { 1.0 } else { zoom.clamp(PANE_ZOOMS[0], PANE_ZOOMS[PANE_ZOOMS.len() - 1]) }
}
