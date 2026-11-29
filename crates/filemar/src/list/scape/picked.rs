//! Items found by the subfolder scan in the landscape: a click picks one (Ctrl or Shift adds or removes), apart
//! from the list's own selection, which a pick replaces. Open, Open in new tab, Open file location, Copy path and
//! Copy name work on the picked items from their context menu, the menu bar, the palette and the shortcuts. A drag
//! of files onto any platform, a scanned subfolder's too, drops them into its folder (onto a file: into the folder
//! it stands in), and that platform rises while the drag hovers over it. The hinterland's platforms take drops too.
//! The metro map's picked stations work the same way through the functions here.

use super::super::geom::V2;
use super::Scape;
use crate::list::view_cx::{ViewMut, ViewRead};
use filemar_scenes::scape::Owner;
use std::path::PathBuf;

impl Scape {
    /// Whether scanned items are picked.
    pub(in crate::list) fn has_picks(&self) -> bool {
        !self.picked.is_empty()
    }

    /// The picked scanned items: path and whether it is a folder.
    pub(in crate::list) fn picked_paths(&self, vcx: &ViewRead<'_>) -> Vec<(PathBuf, bool)> {
        let Some(tree) = self.survey.tree.as_deref() else { return Vec::new() };
        self.picked.iter().map(|&n| (tree.path(vcx.core.folder(), n), tree.nodes()[n as usize].is_folder())).collect()
    }

    /// Number of picked scanned folders.
    pub(in crate::list) fn picked_folders(&self) -> usize {
        let Some(tree) = self.survey.tree.as_deref() else { return 0 };
        self.picked.iter().filter(|&&n| tree.nodes()[n as usize].is_folder()).count()
    }

    /// Picks the scanned item `node` alone, or (`toggle`) adds or removes it; the list's selection goes.
    pub(super) fn pick_node(&mut self, vcx: &mut ViewMut<'_>, node: u32, toggle: bool) {
        vcx.core.sel_mut().clear();
        let picked = &mut self.picked;
        match (toggle, picked.iter().position(|&n| n == node)) {
            (true, Some(pos)) => {
                picked.remove(pos);
            }
            (true, None) => picked.push(node),
            (false, _) => {
                picked.clear();
                picked.push(node);
            }
        }
    }

    /// The platform a drag hovers over.
    pub(in crate::list) fn drop_block(&self) -> Option<u32> {
        self.drops.drop()
    }

    /// The drag left: no platform rises; returns whether one did.
    pub(in crate::list) fn forget_drop(&mut self) -> bool {
        self.drops.take_drop()
    }

    /// The folder a drop at the window point `p` goes to in the landscape: the platform under the pointer, or the
    /// one the file under it stands on, else the shown folder; `None` refuses a folder dropped onto itself or into
    /// a folder below it.
    pub(in crate::list) fn drop_target(
        &mut self,
        vcx: &mut ViewMut<'_>,
        p: V2,
        dragged: &[PathBuf],
    ) -> Option<PathBuf> {
        self.drops.set_drop(None);
        // A scene older than the view would name another item.
        let current = self.paint.area.contains(p) && self.stage.built == Some(self.scene_key(&vcx.read()));
        let Some(b) = self.pick(p).filter(|_| current) else { return Some(vcx.core.folder().to_path_buf()) };
        let scene = &self.stage.scene;
        let platform =
            if scene.blocks()[b as usize].is_platform() { b } else { scene.group_of(b).map_or(0, |g| g.first) };
        let path = match scene.blocks()[platform as usize].owner {
            Owner::Root => return Some(vcx.core.folder().to_path_buf()),
            Owner::Row(row) => {
                let item = *vcx.core.shown().view().get(row as usize)?;
                vcx.core.viewport_mut().set_drop_row(Some(row as usize));
                vcx.item_path(item)
            }
            Owner::Node(n) => self.survey.tree.as_deref()?.path(vcx.core.folder(), n),
            Owner::Behind(i) => self.behind_drop(i)?,
        };
        if dragged.iter().any(|d| path.starts_with(d)) {
            vcx.core.viewport_mut().set_drop_row(None);
            return None;
        }
        self.drops.set_drop(Some(platform));
        self.note_drop(vcx, Some(platform));
        Some(path)
    }
}
