//! A folder's subfolders as one flat tree, read a few levels deep on workers with limits ([`scan`], [`Tree`]); the
//! watcher's changes grafted onto a tree read before ([`with_changes`], [`remap`]); the classes files fall into by
//! their extension ([`FileClass`]). The views that show more than one folder level (landscape, metro, timeline, first
//! person, platformer) build on it.

mod class;
mod graft;
mod scan;
pub use class::FileClass;
pub use graft::{remap, with_changes};
pub use scan::{Contents, Limits, Node, NodeFlag, NodeFlags, NodeId, NodeKind, NodeRange, Tree, scan, scan_one};
