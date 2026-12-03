//! Zoom (Ctrl+mouse wheel, Ctrl+Plus / Ctrl+Minus): makes the current view larger or smaller in steps of its own
//! icon size (rows and cells grow with the icon). The view itself never changes. The landscape has no icons: zoom
//! moves its camera instead; the timeline scales its lane and cards smoothly. The navigation pane and the preview pane zoom by a factor of their own.

use crate::kinds::ModeId;

/// Which way a zoom step goes: larger (in) or smaller (out).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoomStep {
    In,
    Out,
}

/// Icon sizes of the details and list views, one zoom step apart.
pub(crate) const SMALL_SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 96];
/// Icon sizes of the tiles view.
pub(crate) const TILE_SIZES: [u32; 8] = [32, 48, 64, 96, 128, 160, 192, 256];
/// Icon sizes of the medium icons view.
pub(crate) const MEDIUM_SIZES: [u32; 7] = [32, 40, 48, 56, 64, 96, 128];
/// Icon sizes of the large icons view.
pub(crate) const LARGE_SIZES: [u32; 10] = [64, 80, 96, 128, 160, 192, 256, 320, 384, 512];

/// The zoom steps of `view`.
pub fn sizes(view: ModeId) -> &'static [u32] {
    match view {
        ModeId::DETAILS | ModeId::LIST => &SMALL_SIZES,
        ModeId::TILES => &TILE_SIZES,
        ModeId::MEDIUM_ICONS => &MEDIUM_SIZES,
        ModeId::LARGE_ICONS => &LARGE_SIZES,
        _ => &[],
    }
}

/// One zoom step of `view` from icon size `size`: the new size, or `None` at the end of the range.
pub fn step(view: ModeId, size: u32, zoom: ZoomStep) -> Option<u32> {
    let steps = sizes(view);
    if steps.is_empty() {
        return None;
    }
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

/// `size` limited to the range of `view`.
pub fn clamp(view: ModeId, size: u32) -> u32 {
    let steps = sizes(view);
    if steps.is_empty() {
        return size;
    }
    size.clamp(steps[0], steps[steps.len() - 1])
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

/// `zoom` limited to the pane range (1 for a value that is no number).
pub(crate) fn pane_clamp(zoom: f32) -> f32 {
    if zoom.is_nan() { 1.0 } else { zoom.clamp(PANE_ZOOMS[0], PANE_ZOOMS[PANE_ZOOMS.len() - 1]) }
}
