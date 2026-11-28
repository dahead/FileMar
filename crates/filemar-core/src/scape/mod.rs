//! The 3D landscape view (`ViewMode::Landscape`), UI-free: in the spirit of SGI's File System Navigator, the
//! shown folder is a platform with its files as blocks on it and its subfolders as platforms behind it.
//! [`scene`] lays the landscape out, [`scan`] reads the subfolders on a worker, [`behind`] the parent folder behind
//! it, [`route`] finds ways along its roads, [`camera`] and [`project`] turn it into screen polygons (no matrices, no
//! allocation), [`view`] picks what one frame paints and [`sky`] lights the sky by the clock. [`fsn`] lays out the
//! FSN view (`ViewMode::Fsn`) as the same kind of scene, closer to the original; [`steps`] are its arrow keys and
//! [`glide`] moves its scene into a new layout after a prune; [`found`] lights its search's ways and
//! [`map`] draws its overview map.

mod behind;
mod camera;
mod class;
mod found;
mod fsn;
mod glide;
mod layout;
mod map;
mod math;
mod project;
mod route;
mod scan;
mod scene;
mod sky;
mod steps;
mod view;
pub use behind::{BehindKind, Hinterland, read as read_hinterland};
pub use camera::{Camera, FOV_Y, Flight, Travel};
pub use class::FileClass;
pub use found::Found;
pub use fsn::{LIMITS, build as build_fsn};
pub use glide::Glide;
pub use layout::build;
pub use map::{MapFrame, platform_at};
pub use math::{Aabb, Vec3, along, length, vec3};
pub use project::{P2, Poly, Projector, Side, faces};
pub use route::{leg, route};
pub use scan::{Limits, NONE, Node, NodeKind, Tree, scan};
pub use scene::{Block, Link, Look, MAX_ROOT_DIRS, Owner, RootEntries, RootEntry, Scene};
pub use sky::{Daylight, daylight, local_hour, star};
pub use steps::Step;
pub use view::{
    birds_eye, focus as focus_view, fsn_focus, fsn_look_at, fsn_overview, overview, pick_road, pick_way,
    road as road_view, visible as visible_blocks,
};
