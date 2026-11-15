//! Zoom (Ctrl+mouse wheel, Ctrl+Plus / Ctrl+Minus): makes the current view larger or smaller in steps of its own
//! icon size (rows and cells grow with the icon). The view itself never changes. The landscape has no icons: zoom
//! moves its camera instead. The navigation pane and the preview pane zoom by a factor of their own.

use crate::settings::ViewMode;

/// Icon sizes of the details and list views, one zoom step apart.
pub const SMALL_SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 96];
/// Icon sizes of the tiles view.
pub const TILE_SIZES: [u32; 8] = [32, 48, 64, 96, 128, 160, 192, 256];
/// Icon sizes of the medium icons view.
pub const MEDIUM_SIZES: [u32; 7] = [32, 40, 48, 56, 64, 96, 128];
/// Icon sizes of the large icons view.
pub const LARGE_SIZES: [u32; 10] = [64, 80, 96, 128, 160, 192, 256, 320, 384, 512];

/// The zoom steps of `view`.
pub fn sizes(view: ViewMode) -> &'static [u32] {
    match view {
        ViewMode::Details | ViewMode::List => &SMALL_SIZES,
        ViewMode::Tiles => &TILE_SIZES,
        ViewMode::MediumIcons => &MEDIUM_SIZES,
        ViewMode::LargeIcons => &LARGE_SIZES,
        ViewMode::Landscape => &[],
    }
}

/// One zoom step of `view` from icon size `size`: the new size, or `None` at the end of the range.
pub fn step(view: ViewMode, size: u32, larger: bool) -> Option<u32> {
    let steps = sizes(view);
    if steps.is_empty() {
        return None;
    }
    // The step at or above the current size (an older setting may lie between two steps).
    let i = steps.iter().position(|&s| s >= size).unwrap_or(steps.len() - 1);
    if larger {
        let next = if steps[i] > size { i } else { i + 1 };
        steps.get(next).copied()
    } else {
        // Below the smallest step a smaller size still moves up to it only when growing.
        let prev = if steps[i] < size { i } else { i.checked_sub(1)? };
        steps.get(prev).copied()
    }
}

/// `size` limited to the range of `view`.
pub fn clamp(view: ViewMode, size: u32) -> u32 {
    let steps = sizes(view);
    if steps.is_empty() {
        return size;
    }
    size.clamp(steps[0], steps[steps.len() - 1])
}

/// Zoom factors of the navigation pane and the preview pane (Ctrl+mouse wheel over them), one step apart.
pub const PANE_ZOOMS: [f32; 9] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5];

/// One zoom step of a pane from factor `zoom`: the new factor, or `None` at the end of the range.
pub fn pane_step(zoom: f32, larger: bool) -> Option<f32> {
    const EPS: f32 = 0.001;
    let last = PANE_ZOOMS.len() - 1;
    // The step at or above the current factor (an edited setting may lie between two steps).
    let i = PANE_ZOOMS.iter().position(|&z| z >= zoom - EPS).unwrap_or(last);
    if larger {
        let next = if PANE_ZOOMS[i] > zoom + EPS { i } else { i + 1 };
        PANE_ZOOMS.get(next).copied()
    } else {
        let prev = if PANE_ZOOMS[i] < zoom - EPS { i } else { i.checked_sub(1)? };
        PANE_ZOOMS.get(prev).copied()
    }
}

/// `zoom` limited to the pane range (1 for a value that is no number).
pub fn pane_clamp(zoom: f32) -> f32 {
    if zoom.is_nan() { 1.0 } else { zoom.clamp(PANE_ZOOMS[0], PANE_ZOOMS[PANE_ZOOMS.len() - 1]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ViewMode::*;

    #[test]
    fn pane_zoom_steps_up_and_down_from_the_default() {
        assert_eq!(pane_step(1.0, true), Some(1.1));
        assert_eq!(pane_step(1.0, false), Some(0.9));
    }

    #[test]
    fn pane_zoom_stops_at_both_ends() {
        assert_eq!(pane_step(2.5, true), None);
        assert_eq!(pane_step(0.8, false), None);
    }

    #[test]
    fn pane_zoom_between_steps_moves_to_the_neighbors() {
        assert_eq!(pane_step(1.2, true), Some(1.25));
        assert_eq!(pane_step(1.2, false), Some(1.1));
        assert_eq!(pane_step(9.0, false), Some(2.5));
    }

    #[test]
    fn pane_clamp_keeps_the_range() {
        assert_eq!(pane_clamp(f32::NAN), 1.0);
        assert_eq!(pane_clamp(0.1), 0.8);
        assert_eq!(pane_clamp(1.3), 1.3);
    }

    #[test]
    fn zoom_keeps_the_view_and_grows_its_icons() {
        assert_eq!(step(Details, 16, true), Some(20));
    }

    #[test]
    fn zoom_out_shrinks_one_step() {
        assert_eq!(step(Tiles, 64, false), Some(48));
    }

    #[test]
    fn stops_at_the_smallest_size() {
        assert_eq!(step(List, 16, false), None);
    }

    #[test]
    fn stops_at_the_largest_size() {
        assert_eq!(step(LargeIcons, 512, true), None);
    }

    #[test]
    fn size_between_steps_moves_to_the_next_step() {
        assert_eq!(step(LargeIcons, 100, true), Some(128));
    }

    #[test]
    fn size_between_steps_moves_to_the_previous_step() {
        assert_eq!(step(LargeIcons, 100, false), Some(96));
    }

    #[test]
    fn size_above_the_range_shrinks_to_the_largest_step() {
        assert_eq!(step(MediumIcons, 200, false), Some(128));
    }

    #[test]
    fn clamp_limits_to_the_view_range() {
        assert_eq!(clamp(Details, 300), 96);
    }
}
