//! Flights between folders in the landscape. Going into a subfolder whose platform is in the scene (a double click,
//! Enter, the address bar) builds the new scene with that platform as its root in the same place and flies the
//! camera from where it was to the new overview; going up to a folder above (Up, Back, a breadcrumb) puts the
//! platform of the folder left behind where the old root stood and flies back out; going to a sibling in the
//! hinterland flies into its platform like into a subfolder's. Other moves place the camera at the overview at
//! once, and with reduced motion every flight arrives at once. Every such move joins the lit trail.

use super::Scape;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::scape as sm;
use filemar_scenes::scape::Owner;
use filemar_scenes::scape::Vec3;
use filemar_scenes::scape::{Camera, Flight};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// A flight waiting for the scene of the folder it leads to.
pub(super) struct Pending {
    to: PathBuf,
    arrival: Arrival,
}

enum Arrival {
    /// Into a subfolder: the camera relative to the front of the platform that becomes the new root.
    Into(Camera),
    /// Out to a folder above: the camera relative to the old root's front, and the names leading down from the
    /// new folder to the old one.
    Out { camera: Camera, down: Vec<OsString> },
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

/// `camera` moved by `offset` on the ground.
fn shifted(camera: Camera, offset: Vec3) -> Camera {
    Camera { pos: camera.pos + offset, ..camera }
}

impl Scape {
    /// The list is about to show `to`: remembers how the camera stands to the platform of `to` (or, going up, to
    /// the shown folder's own platform) while the scene still shows the folder being left.
    pub(in crate::list) fn leaving(&mut self, vcx: &mut ViewMut<'_>, to: &Path) {
        self.rig.arrival = None;
        let current = self.stage.built == Some(self.scene_key(&vcx.read())) && self.placed.folder == vcx.core.folder();
        // Search results come from many folders: their platforms are no subfolders of the shown one.
        if !self.is_landscape(&vcx.read()) || !current || vcx.in_search() || vcx.core.folder().as_os_str().is_empty() {
            return;
        }
        self.note_trail(vcx, to);
        let camera = self.rig.camera;
        let sibling = self
            .block_of_path(&vcx.read(), to)
            .filter(|&b| matches!(self.stage.scene.blocks()[b as usize].owner, Owner::Behind(_)));
        let arrival = if let Some(b) = sibling.filter(|_| to.parent() == vcx.core.folder().parent()) {
            let front = self.stage.scene.blocks()[b as usize].front();
            Some(Arrival::Into(shifted(camera, -front)))
        } else if let Ok(rel) = to.strip_prefix(vcx.core.folder()) {
            self.platform_of(&vcx.read(), &names(rel)).map(|(b, _)| {
                let front = self.stage.scene.blocks()[b as usize].front();
                Arrival::Into(shifted(camera, -front))
            })
        } else if let Ok(rel) = vcx.core.folder().strip_prefix(to) {
            let down = names(rel);
            let root = self.stage.scene.blocks().first().filter(|_| !down.is_empty());
            root.map(|root| Arrival::Out { camera: shifted(camera, -root.front()), down })
        } else {
            None
        };
        self.rig.arrival = arrival.map(|arrival| Pending { to: to.to_path_buf(), arrival });
    }

    /// Starts the flight remembered when the folder changed, once the new scene has the platform it starts from
    /// (going up, the folder may still be read: the flight waits for it).
    pub(super) fn arrive(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        // One left for another folder (the tab showed it in another view) is of no use.
        let Some(pending) = self.rig.arrival.take().filter(|p| p.to == vcx.core.folder()) else { return };
        let scene = &self.stage.scene;
        let start = match &pending.arrival {
            Arrival::Into(camera) => match scene.blocks().first() {
                Some(root) => shifted(*camera, root.front()),
                None => return,
            },
            Arrival::Out { camera, down } => match self.platform_of(&vcx.read(), down) {
                Some((b, _)) => shifted(*camera, self.stage.scene.blocks()[b as usize].front()),
                None => {
                    if vcx.is_loading() {
                        self.rig.arrival = Some(pending);
                    }
                    return;
                }
            },
        };
        let to = self.overview_pose(&vcx.read());
        let duration = crate::anim::duration(sm::ARRIVAL, Shared::get(cx).settings());
        self.rig.camera = start;
        self.rig.flight = Some(Flight::new(start, to, crate::anim::now(), duration));
        self.rig.travel = None;
        // Not moved by the user: the flight keeps heading for the overview while the items stream in.
        self.placed.moved = false;
    }

    /// The platform in the current scene of the folder `down` names below the shown one, or of the deepest folder
    /// on the way there that the scene has, with the number of names it got through.
    pub(super) fn platform_of(&self, vcx: &ViewRead<'_>, down: &[OsString]) -> Option<(u32, usize)> {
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
            match child.and_then(|c| self.block_of_node(c)) {
                Some(b) => (found, node, depth) = (b, child, depth + 1),
                None => break,
            }
        }
        Some((found, depth))
    }
}
