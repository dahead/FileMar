//! Zoom (Ctrl+mouse wheel, Ctrl+Plus / Ctrl+Minus): makes the current view larger or smaller in steps of its own
//! icon size (rows and cells grow with the icon). The view itself never changes. The landscape has no icons: zoom
//! moves its camera instead.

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

#[cfg(test)]
mod tests {
    use super::*;
    use ViewMode::*;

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
