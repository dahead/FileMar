//! The metro map view (mode `"Metro"`), UI-free: a folder tree read by `filemar_fs::tree::scan` (node 0 is the map's
//! top folder) laid out as a route map in the style of a transit network map. Every shown folder is a station; each
//! subfolder of the top station starts a line of its own color that runs on down its biggest subfolders, and the way to
//! "YOU" (the tab's folder) branches off it. Going down a line (deeper levels) reads a path, sideways are siblings.
//! [`layout`] picks the stations, places them on levels and packs them side by side.
//!
//! Coordinates are a [`MapPoint`]: `d` the depth (grows with the folder level), `b` the breadth across it. The view maps them
//! to the screen per its `Orientation`: horizontal (depth to the right, the default: siblings stack like rows) or
//! vertical (depth downwards, like a metro map hanging from its top station).

mod layout;
mod metrics;

pub(crate) use layout::{LineId, Map, MapPoint, Side, StationId, StationKind, TOP_NODE, layout};
pub(crate) use metrics::Metrics;
