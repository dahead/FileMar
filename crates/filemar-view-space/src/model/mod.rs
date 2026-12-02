//! The space views (icicle, treemap, sunburst), UI-free: they draw one size tree of the tab's folder, a
//! [`UsageTree`] from the Disk usage scan (complete sizes of every folder, the largest files of each folder and the
//! rest summed up in one "smaller files" node, children largest first). [`Spans`] places every node along its
//! root's size, which the icicle lays out in rows ([`icicle`]); the treemap nests rectangles ([`treemap`]); paths
//! find their nodes ([`node_of`]); folder colors are inherited down the tree ([`folder_colors`]); one folder is
//! brought up to date with its items without a scan ([`patch`]). A folder that is not scanned (a server folder,
//! search results) gets a flat tree of the list's items ([`flat`]).

mod icicle;
mod patch;
mod tree;
mod treemap;

pub(crate) use icicle::{Bar, Frame as IcicleFrame, layout as icicle_layout, window_of as icicle_window_of};
pub(crate) use patch::patch_level;
pub(crate) use tree::{NONE, Spans, class, common_ancestor, flat, folder_colors, is_below, node_of, os_name};
pub(crate) use treemap::{Cell as TreemapCell, Frame as TreemapFrame, layout as treemap_layout};
