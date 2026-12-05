//! The scene read together with what it stands for ([`Sight`]: the stage and the survey): the paths of blocks and the
//! blocks of paths, through the list's items, the scan's nodes and the hinterland.

use super::live::DropHint;
use super::{SceneKey, Stage, Survey};
use crate::model::Owner;
use filemar_view::view_cx::ViewRead;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// The scene and what its blocks stand for, read.
#[derive(Clone, Copy)]
pub(super) struct Sight<'a> {
    pub(super) stage: &'a Stage,
    pub(super) survey: &'a Survey,
}

/// The folder names of the relative path `rel`.
pub(super) fn names(rel: &Path) -> Vec<OsString> {
    rel.components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_owned()),
            _ => None,
        })
        .collect()
}

impl Sight<'_> {
    /// The path of the folder or file block `b` stands for.
    pub(super) fn block_path(self, vcx: &ViewRead<'_>, b: u32) -> Option<PathBuf> {
        match self.stage.scene.blocks().get(b as usize)?.owner {
            Owner::Root => Some(vcx.core.folder().to_path_buf()),
            Owner::Row(row) => {
                vcx.core.shown().view().get(row as usize).and_then(|&i| vcx.item_location(i)).map(|f| f.to_path_buf())
            }
            Owner::Node(n) => self.survey.tree.as_deref().map(|t| t.path(vcx.core.folder(), n)),
            Owner::Behind(_) => None,
        }
    }

    /// The platform in the current scene of the folder `down` names below the shown one, or of the deepest folder
    /// on the way there that the scene has, with the number of names it got through.
    pub(super) fn platform_of(self, vcx: &ViewRead<'_>, down: &[OsString]) -> Option<(u32, usize)> {
        let (first, rest) = down.split_first()?;
        let scene = &self.stage.scene;
        let row_named = |row: u32| {
            vcx.core
                .shown()
                .view()
                .get(row as usize)
                .is_some_and(|&i| vcx.core.listing().os_name(i) == first.as_os_str())
        };
        let mut found =
            scene.blocks().iter().position(|b| b.is_platform() && matches!(b.owner, Owner::Row(r) if row_named(r)))?
                as u32;
        let mut depth = 1;
        let Some(tree) = self.survey.tree.as_deref() else { return Some((found, depth)) };
        let mut node = (0..tree.tops()).find(|&n| tree.os_name(n) == first.as_os_str());
        for name in rest {
            let child = node.and_then(|n| {
                tree.children(n).find(|&c| tree.nodes()[c as usize].is_folder() && tree.os_name(c) == name.as_os_str())
            });
            match child.and_then(|c| self.stage.block_of_node(c)) {
                Some(b) => (found, node, depth) = (b, child, depth + 1),
                None => break,
            }
        }
        Some((found, depth))
    }

    /// The platform of folder `path` in the scene: the shown folder, a folder below it, the parent or a sibling.
    pub(super) fn block_of_path(self, vcx: &ViewRead<'_>, path: &Path) -> Option<u32> {
        let scene = &self.stage.scene;
        if let Ok(rel) = path.strip_prefix(vcx.core.folder()) {
            let names = names(rel);
            if names.is_empty() {
                return (!scene.blocks().is_empty()).then_some(0);
            }
            return self.platform_of(vcx, &names).filter(|&(_, depth)| depth == names.len()).map(|(b, _)| b);
        }
        let h = self.survey.behind.as_deref()?;
        if path == h.parent() {
            return scene.block_of(Owner::Behind(0));
        }
        let sibling = h.sibling(path.file_name()?).filter(|_| path.parent() == Some(h.parent()))?;
        scene.block_of(Owner::Behind(sibling))
    }

    /// The platform a drop hint names in the current scene (`key`).
    pub(super) fn hint_block(self, vcx: &ViewRead<'_>, key: SceneKey, hint: DropHint) -> Option<u32> {
        let scene = &self.stage.scene;
        match hint {
            DropHint::Item(r) => vcx
                .core
                .content()
                .resolve(r)
                .and_then(|item| self.stage.block_of_item(key, item))
                .filter(|&b| scene.blocks()[b as usize].is_platform()),
            DropHint::Node(n, version) if version == self.survey.tree_version => self.stage.block_of_node(n),
            DropHint::Node(..) => None,
            DropHint::Behind(i) => {
                scene.block_of(Owner::Behind(i)).filter(|&b| scene.blocks()[b as usize].is_platform())
            }
        }
    }

    /// The drop hint for the platform `b`.
    pub(super) fn drop_hint(self, vcx: &ViewRead<'_>, b: u32) -> Option<DropHint> {
        match self.stage.scene.blocks()[b as usize].owner {
            Owner::Row(row) => {
                vcx.core.shown().view().get(row as usize).map(|&i| DropHint::Item(vcx.core.content().item_ref(i)))
            }
            Owner::Node(n) => Some(DropHint::Node(n, self.survey.tree_version)),
            Owner::Behind(i) => Some(DropHint::Behind(i)),
            Owner::Root => None,
        }
    }
}
