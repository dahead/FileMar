//! The metro map view (`ViewMode::Metro`), UI-free: a folder tree read by core `scape::scan` (node 0 is the map's top
//! folder) laid out as a route map in the style of a transit network map. Every shown folder is a station; each
//! subfolder of the top station starts a line of its own color that runs on down its biggest subfolders, and the
//! way to "YOU" (the tab's folder) branches off it. Going down a line (deeper levels) reads a path, sideways are
//! siblings. [`layout`] picks the stations, places them on levels and packs them side by side; [`live`] grafts the
//! watcher's changes onto the tree and finds an old tree's nodes again in a new one.
//!
//! Coordinates are `(d, b)`: `d` the depth (grows with the folder level), `b` the breadth across it. The view maps
//! them to the screen per [`Orientation`].

mod layout;
mod live;
mod metrics;

pub use layout::{Map, NO_LINE, Side, Station, StationKind, layout};
pub use live::{remap, with_changes};
pub use metrics::{Metrics, Orientation};
