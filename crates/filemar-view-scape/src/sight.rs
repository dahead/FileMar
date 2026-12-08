//! The scene read together with what it stands for ([`Sight`]: the stage and the survey): the paths of blocks and the
//! blocks of paths, through the list's items, the scan's nodes and the hinterland.

use super::live::DropHint;
use super::{SceneKey, Stage, Survey};
use crate::model::{Behind, BlockId, Owner};
use filemar_view::view_cx::ViewRead;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// The scene and what its blocks stand for, read.
#[derive(Clone, Copy)]
pub(super) struct Sight<'a> {
    pub(super) stage: &'a Stage,
    pub(super) survey: &'a Survey,
}

/// The folder names leading down from a folder to one below it (none: the folder itself).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Descent(Vec<OsString>);

impl Descent {
    /// The way down from `upper` to `lower` (`None`: `lower` is neither `upper` nor below it).
    pub(super) fn between(upper: &Path, lower: &Path) -> Option<Descent> {
        let rel = lower.strip_prefix(upper).ok()?;
        let names = rel.components().filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_owned()),
            Component::Prefix(_) | Component::RootDir | Component::CurDir | Component::ParentDir => None,
        });
        Some(Descent(names.collect()))
    }

    pub(super) fn names(&self) -> &[OsString] {
        &self.0
    }

    /// Whether it leads nowhere: both folders are the same.
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// How far the scene follows a way down: the platform of the deepest folder it has, and whether that is the
/// folder the way leads to.
#[derive(Clone, Copy)]
pub(super) struct Reached {
    pub(super) platform: BlockId,
    pub(super) whole: bool,
}

impl Sight<'_> {
    /// The path of the folder or file block `b` stands for.
    pub(super) fn block_path(self, vcx: &ViewRead<'_>, b: BlockId) -> Option<PathBuf> {
        match self.stage.scene.block(b)?.owner {
            Owner::Root => Some(vcx.core.folder().to_path_buf()),
            Owner::Row(row) => {
                row.item(vcx.core.shown().view()).and_then(|i| vcx.item_location(i)).map(|f| f.to_path_buf())
            }
            Owner::Node(n) => self.survey.tree.as_deref().map(|t| t.path(vcx.core.folder(), n)),
            Owner::Behind(_) => None,
        }
    }

    /// The platform in the current scene of the folder `down` leads to below the shown one, or of the deepest
    /// folder on the way there that the scene has.
    pub(super) fn platform_of(self, vcx: &ViewRead<'_>, down: &Descent) -> Option<Reached> {
        let (first, rest) = down.names().split_first()?;
        let scene = &self.stage.scene;
        let row_named = |row: filemar_fs::listing::Row| {
            row.item(vcx.core.shown().view()).is_some_and(|i| vcx.core.listing().os_name(i) == first.as_os_str())
        };
        let (mut found, _) =
            scene.blocks_by_id().find(|(_, b)| b.is_platform() && matches!(b.owner, Owner::Row(r) if row_named(r)))?;
        let mut depth = 1;
        let reached = |platform, depth: usize| Reached { platform, whole: depth == down.names().len() };
        let Some(tree) = self.survey.tree.as_deref() else { return Some(reached(found, depth)) };
        let mut node = tree.tops().find(|&n| tree.os_name(n) == first.as_os_str());
        for name in rest {
            let child = node
                .and_then(|n| tree.children(n).find(|&c| tree[c].is_folder() && tree.os_name(c) == name.as_os_str()));
            match child.and_then(|c| self.stage.block_of_node(c)) {
                Some(b) => (found, node, depth) = (b, child, depth + 1),
                None => break,
            }
        }
        Some(reached(found, depth))
    }

    /// The platform of folder `path` in the scene: the shown folder, a folder below it, the parent or a sibling.
    pub(super) fn block_of_path(self, vcx: &ViewRead<'_>, path: &Path) -> Option<BlockId> {
        let scene = &self.stage.scene;
        if let Some(down) = Descent::between(vcx.core.folder(), path) {
            if down.is_empty() {
                return scene.root().map(|_| BlockId::ROOT);
            }
            return self.platform_of(vcx, &down).filter(|r| r.whole).map(|r| r.platform);
        }
        let h = self.survey.behind.as_deref()?;
        if path == h.parent() {
            return scene.block_of(Owner::Behind(Behind::Parent));
        }
        let sibling = h.sibling(path.file_name()?).filter(|_| path.parent() == Some(h.parent()))?;
        scene.block_of(Owner::Behind(Behind::Sibling(sibling)))
    }

    /// The platform a drop hint names in the current scene (`key`).
    pub(super) fn hint_block(self, vcx: &ViewRead<'_>, key: SceneKey, hint: DropHint) -> Option<BlockId> {
        let scene = &self.stage.scene;
        match hint {
            DropHint::Item(r) => vcx
                .core
                .content()
                .resolve(r)
                .and_then(|item| self.stage.block_of_item(key, item))
                .filter(|&b| scene[b].is_platform()),
            DropHint::Node { node, tree } => {
                self.stage.block_of_node(node).filter(|_| tree == self.survey.tree_version)
            }
            DropHint::Behind(i) => scene.block_of(Owner::Behind(i)).filter(|&b| scene[b].is_platform()),
        }
    }

    /// The drop hint for the platform `b`.
    pub(super) fn drop_hint(self, vcx: &ViewRead<'_>, b: BlockId) -> Option<DropHint> {
        match self.stage.scene[b].owner {
            Owner::Row(row) => {
                row.item(vcx.core.shown().view()).map(|i| DropHint::Item(vcx.core.content().item_ref(i)))
            }
            Owner::Node(node) => Some(DropHint::Node { node, tree: self.survey.tree_version }),
            Owner::Behind(i) => Some(DropHint::Behind(i)),
            Owner::Root => None,
        }
    }
}
