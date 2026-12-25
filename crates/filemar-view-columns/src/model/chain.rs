//! The folders on the way to the shown folder: one column each.

use filemar_fs::path::{PathCase, Place};
use std::ffi::OsString;

/// One folder on the way to the shown folder, and the name of its child the way leads through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChainLink {
    pub(crate) folder: Place,
    pub(crate) child: OsString,
}

/// The folders from the chain's start down to the parent of the shown folder, in that order. The start is the
/// deepest of the navigation pane's places the shown folder lies below, else the root of the file system or of the
/// server; a shown folder that is the start itself has an empty chain. The way to a folder inside an archive leads
/// through the archive file in its folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ColumnChain {
    links: Vec<ChainLink>,
}

impl ColumnChain {
    /// The chain to `folder`, started at the deepest of `starts` that `folder` lies at or below, with paths
    /// compared as `case` says.
    pub(crate) fn to(folder: &Place, starts: &[Place], case: PathCase) -> ColumnChain {
        let mut links = Vec::new();
        let mut at = folder.clone();
        // Upwards the deepest start comes first.
        while !starts.iter().any(|start| start.same(&at, case)) {
            let Some(parent) = at.parent(false).filter(|parent| !parent.is_virtual()) else { break };
            let Some(child) = at.name().map(OsString::from) else { break };
            links.push(ChainLink { folder: parent.clone(), child });
            at = parent;
        }
        links.reverse();
        ColumnChain { links }
    }

    pub(crate) fn links(&self) -> &[ChainLink] {
        &self.links
    }
}
