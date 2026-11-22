//! The metro map view (`ViewMode::Metro`), UI-free: a folder tree read by core `scape::scan` (node 0 is the map's top
//! folder) laid out as a transit network map. Every folder is a station, the way from a folder to a subfolder is a
//! line segment, each subfolder of the top station starts a line of its own color that its deeper branches keep.
//! Going down a line (deeper levels) reads a path, sideways are siblings. [`layout`] places the stations on levels
//! and packs the subtrees side by side; [`route`] rounds the octilinear ways between them.
//!
//! Coordinates are `(d, b)`: `d` the depth (grows with the folder level), `b` the breadth across it. The view maps
//! them to the screen per [`Orientation`].

pub mod layout;
pub mod route;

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
    /// Least distance between two levels.
    pub level_gap: f32,
    /// Least room between the extents (station and label) of two neighbors on one level.
    pub sibling_gap: f32,
    /// Distance between two lines running side by side.
    pub band: f32,
    /// Straight run out of a station before a line may turn sideways (in left to right: room for the label).
    pub stub: f32,
    /// Straight run into a station after the last bend.
    pub entry: f32,
    /// Radius of a bend.
    pub bend: f32,
    pub stop_radius: f32,
    pub interchange_radius: f32,
    /// Distance between a station and its label, and the label's height.
    pub label_gap: f32,
    pub label_height: f32,
    /// Width of the label of a "+n" station.
    pub more_label: f32,
    /// Subfolders a station shows at most; the rest are one "+n" station.
    pub fold: usize,
}
