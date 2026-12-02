//! The tags of a scan's nodes, read from the tag index on the scan's worker (the FSN view's and metro's tag marks).

use crate::view_host::ViewHost;
use filemar_scenes::scape::Tree;
use std::path::Path;

/// Stored tag values of scan nodes (node, value).
pub type NodeTags = Vec<(u32, Box<str>)>;

/// The tags of `tree`'s nodes below `root` as the tag index knows them (blocking: on the worker).
pub fn node_tags(host: &dyn ViewHost, tree: &Tree, root: &Path) -> NodeTags {
    let mut found: NodeTags = host
        .tags_under(root.to_path_buf())
        .into_iter()
        .filter_map(|(path, value)| Some((tree.find(root, &path)?, value.into_boxed_str())))
        .collect();
    found.sort_unstable_by_key(|(n, _)| *n);
    found
}
