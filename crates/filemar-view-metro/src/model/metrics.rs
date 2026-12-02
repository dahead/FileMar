//! The map's orientation and the sizes its layout works with.

/// How the map lies on screen: depth to the right (the default: siblings stack like rows), or downwards (like a
/// metro map hanging from its top station).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Orientation {
    #[default]
    LeftRight,
    TopDown,
}

/// Sizes the layout works with (pixels at zoom 1).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Metrics {
    /// Distance between the top and the first level, and between two deeper levels.
    pub top_gap: f32,
    pub level_gap: f32,
    /// Least room between the extents (station and label) of two neighbors on one level.
    pub sibling_gap: f32,
    pub top_radius: f32,
    pub stop_radius: f32,
    /// Distance between a station and its label, and the label's height.
    pub label_gap: f32,
    pub label_height: f32,
    /// Subfolders the top and the "YOU" station show at most.
    pub fold: usize,
}
