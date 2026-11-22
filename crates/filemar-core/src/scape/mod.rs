//! The 3D landscape view (`ViewMode::Landscape`), UI-free: in the spirit of SGI's File System Navigator, the
//! shown folder is a platform with its files as blocks on it and its subfolders as platforms behind it.
//! [`scene`] lays the landscape out, [`scan`] reads the subfolders on a worker, [`behind`] the parent folder behind
//! it, [`route`] finds ways along its roads, [`camera`] and [`project`] turn it into screen polygons (no matrices, no
//! allocation), [`view`] picks what one frame paints and [`sky`] lights the sky by the clock. [`fsn`] lays out the
//! FSN view (`ViewMode::Fsn`) as the same kind of scene, closer to the original; [`steps`] are its arrow keys and
//! [`glide`] moves its scene into a new layout after a prune; [`found`] lights its search's ways,
//! [`map`] draws its overview map and [`saved`] keeps its last scans.

pub mod behind;
pub mod camera;
pub mod class;
pub mod found;
pub mod fsn;
pub mod glide;
pub mod map;
pub mod math;
pub mod project;
pub mod route;
pub mod saved;
pub mod scan;
pub mod scene;
pub mod sky;
pub mod steps;
pub mod view;
