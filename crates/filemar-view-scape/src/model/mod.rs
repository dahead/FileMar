//! The 3D landscape view (mode `"Landscape"`), UI-free: in the spirit of SGI's File System Navigator, the shown folder
//! is a platform with its files as blocks on it and its subfolders as platforms behind it. [`scene`] lays the landscape
//! out, [`behind`] the parent folder behind it, [`route`] finds ways along its roads, [`camera`] and [`project`] turn
//! it into screen polygons (no matrices, no allocation), [`view`] picks what one frame paints and [`sky`] lights the
//! sky by the clock. [`fsn`] lays out the FSN view (mode `"Fsn"`) as the same kind of scene, closer to the original;
//! [`steps`] are its arrow keys and [`glide`] moves its scene into a new layout after a prune; [`found`] lights its
//! search's ways and [`map`] draws its overview map. Blocks, roads and road members are named by the ids in [`ids`].

mod behind;
mod camera;
mod found;
mod fsn;
mod glide;
mod ids;
mod layout;
mod map;
mod math;
mod project;
mod route;
mod scene;
mod sky;
mod steps;
mod view;
pub(crate) use behind::{Behind, Hinterland, read as read_hinterland};
pub(crate) use camera::{Camera, FOV_Y, Flight, Travel};
pub(crate) use found::Found;
pub(crate) use fsn::{LIMITS, build as build_fsn};
pub(crate) use glide::Glide;
pub(crate) use ids::{BlockId, MemberIx, RoadId};
pub(crate) use layout::build;
pub(crate) use map::{MapFrame, platform_at};
pub(crate) use math::{Aabb, Vec3, along, length, vec3};
pub(crate) use project::{P2, Poly, Projector, Side, faces};
pub(crate) use route::{leg, route};
pub(crate) use scene::{Block, EntryKind, KnownSize, Link, Look, MAX_ROOT_DIRS, Owner, RootEntries, RootEntry, Scene};
pub(crate) use sky::{Daylight, Star, daylight, local_hour, star};
pub(crate) use steps::Step;
pub(crate) use view::Seen;
pub(crate) use view::{
    birds_eye, focus as focus_view, fsn_focus, fsn_look_at, fsn_overview, overview, pick_road, pick_way,
    road as road_view, visible as visible_blocks,
};
