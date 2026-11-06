//! Zoom (Ctrl+mouse wheel, Ctrl+Plus / Ctrl+Minus): steps from small to large through the views, then the large
//! icons grow in steps up to 256 px (FileMan's behavior).

use crate::settings::ViewMode;

/// Views from smallest to largest.
pub const ORDER: [ViewMode; 5] =
    [ViewMode::List, ViewMode::Details, ViewMode::Tiles, ViewMode::MediumIcons, ViewMode::LargeIcons];

/// Sizes of the large icons, one zoom step apart.
pub const LARGE_SIZES: [u32; 7] = [64, 80, 96, 128, 160, 192, 256];

/// One zoom step from `view` (with large icons of `large` px): the new view and large icon size, or `None` at the
/// end of the range.
pub fn step(view: ViewMode, large: u32, larger: bool) -> Option<(ViewMode, u32)> {
    if view == ViewMode::LargeIcons {
        // The step at or above the current size (an older setting may lie between two steps).
        let i = LARGE_SIZES.iter().position(|&s| s >= large).unwrap_or(LARGE_SIZES.len() - 1);
        return match (larger, i) {
            (false, 0) => Some((ViewMode::MediumIcons, large)),
            (false, i) => Some((view, LARGE_SIZES[i - 1])),
            (true, i) => {
                let next = if LARGE_SIZES[i] > large { i } else { i + 1 };
                LARGE_SIZES.get(next).map(|&s| (view, s))
            }
        };
    }
    let pos = ORDER.iter().position(|&v| v == view)?;
    let target = if larger { pos + 1 } else { pos.checked_sub(1)? };
    let next = *ORDER.get(target)?;
    // From medium icons into the large ones: start small, so every step grows a little.
    let size = if next == ViewMode::LargeIcons { LARGE_SIZES[0] } else { large };
    Some((next, size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ViewMode::*;

    #[test]
    fn steps_through_the_views() {
        assert_eq!(step(List, 96, true), Some((Details, 96)));
        assert_eq!(step(Details, 96, true), Some((Tiles, 96)));
        assert_eq!(step(Tiles, 96, false), Some((Details, 96)));
    }

    #[test]
    fn stops_at_the_smallest_view() {
        assert_eq!(step(List, 96, false), None);
    }

    #[test]
    fn large_icons_start_at_the_smallest_size() {
        assert_eq!(step(MediumIcons, 200, true), Some((LargeIcons, 64)));
    }

    #[test]
    fn large_icons_grow_and_shrink_in_steps() {
        assert_eq!(step(LargeIcons, 96, true), Some((LargeIcons, 128)));
        assert_eq!(step(LargeIcons, 96, false), Some((LargeIcons, 80)));
        assert_eq!(step(LargeIcons, 64, false), Some((MediumIcons, 64)));
    }

    #[test]
    fn size_between_steps_moves_to_the_next_step() {
        assert_eq!(step(LargeIcons, 100, true), Some((LargeIcons, 128)));
        assert_eq!(step(LargeIcons, 100, false), Some((LargeIcons, 96)));
    }

    #[test]
    fn stops_at_the_largest_size() {
        assert_eq!(step(LargeIcons, 256, true), None);
    }
}
