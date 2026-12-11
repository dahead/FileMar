//! The folders on the way to the shown folder: one column each.

use filemar_fs::path::{LocalPath, PathCase};
use std::ffi::OsString;

/// One folder on the way to the shown folder, and the name of its child the way leads through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChainLink {
    pub(crate) folder: LocalPath,
    pub(crate) child: OsString,
}

/// The folders from the chain's start down to the parent of the shown folder, in that order. The start is the
/// deepest of the navigation pane's places the shown folder lies below, else the root of the file system; a shown
/// folder that is the start itself has an empty chain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ColumnChain {
    links: Vec<ChainLink>,
}

impl ColumnChain {
    /// The chain to `folder`, started at the deepest of `starts` that `folder` lies at or below, with paths
    /// compared as `case` says.
    pub(crate) fn to<'a>(
        folder: &LocalPath,
        starts: impl IntoIterator<Item = &'a LocalPath>,
        case: PathCase,
    ) -> ColumnChain {
        let start = starts
            .into_iter()
            .filter(|start| case.is_under(folder, start))
            .max_by_key(|start| start.components().count());
        let mut links = Vec::new();
        let mut at = folder.clone();
        while !start.is_some_and(|start| start.same(&at, case)) {
            let (Some(parent), Some(child)) = (at.folder(), at.file_name()) else { break };
            links.push(ChainLink { folder: parent.clone(), child: child.to_os_string() });
            at = parent;
        }
        links.reverse();
        ColumnChain { links }
    }

    pub(crate) fn links(&self) -> &[ChainLink] {
        &self.links
    }
}
