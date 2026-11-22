//! The metro map view (`ViewMode::Metro`), UI-free: a folder tree read by core `scape::scan` (node 0 is the map's top
//! folder) laid out as a route map in the style of a transit network map. Every shown folder is a station; each
//! subfolder of the top station starts a line of its own color that runs on down its biggest subfolders, and the
//! way to "YOU" (the tab's folder) branches off it. Going down a line (deeper levels) reads a path, sideways are
//! siblings. [`layout`] picks the stations, places them on levels and packs them side by side; [`live`] grafts the
//! watcher's changes onto the tree and finds an old tree's nodes again in a new one.
//!
//! Coordinates are `(d, b)`: `d` the depth (grows with the folder level), `b` the breadth across it. The view maps
//! them to the screen per [`Orientation`].

pub mod layout;
pub mod live;

pub use layout::{Map, NO_LINE, Side, Station, StationKind, layout};

/// How the map lies on screen: depth to the right (the default: siblings stack like rows), or downwards (like a
/// metro map hanging from its top station).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    LeftRight,
    TopDown,
}

/// Sizes the layout works with (pixels at zoom 1).
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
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
