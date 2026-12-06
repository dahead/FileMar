//! The tags of a scan's nodes, read from the tag index on the scan's worker (the FSN view's and metro's tag marks).

use crate::view_host::ViewHost;
use filemar_core::tags::ItemTags;
use filemar_fs::path::LocalPath;
use filemar_fs::tree::{NodeId, Tree};

/// The tags of scan nodes, by node.
pub type NodeTags = Vec<(NodeId, ItemTags)>;

/// The tags of `tree`'s nodes below `root` as the tag index knows them (blocking: on the worker).
pub fn node_tags(host: &dyn ViewHost, tree: &Tree, root: &LocalPath) -> NodeTags {
    let mut found: NodeTags = host
        .tags_under(root.clone())
        .into_iter()
        .filter_map(|(path, tags)| Some((tree.find(root, &path)?, tags)))
        .collect();
    found.sort_unstable_by_key(|(n, _)| *n);
    found
}
