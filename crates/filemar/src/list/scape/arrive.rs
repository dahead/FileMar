//! Flights between folders in the landscape. Going into a subfolder whose platform is in the scene (a double click,
//! Enter, the address bar) builds the new scene with that platform as its root in the same place and flies the
//! camera from where it was to the new overview; going up to a folder above (Up, Back, a breadcrumb) puts the
//! platform of the folder left behind where the old root stood and flies back out; going to a sibling in the
//! hinterland flies into its platform like into a subfolder's. Other moves place the camera at the overview at
//! once, and with reduced motion every flight arrives at once. Every such move joins the lit trail.

use super::super::FileList;
use crate::shared::Shared;
use crate::theme::scape as sm;
use filemar_core::scape::camera::{Camera, Flight};
use filemar_core::scape::math::Vec3;
use filemar_core::scape::scene::Owner;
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

impl FileList {
    /// The list is about to show `to`: remembers how the camera stands to the platform of `to` (or, going up, to
    /// the shown folder's own platform) while the scene still shows the folder being left.
    pub(in crate::list) fn scape_leaving(&mut self, to: &Path) {
        if let Some(scape) = self.views.scape.made_mut() {
            scape.arrival = None;
        }
        let current =
            self.views.scape.built == Some(self.scape_key()) && self.views.scape.placed_for == self.core.folder;
        // Search results come from many folders: their platforms are no subfolders of the shown one.
        if !self.is_landscape() || !current || self.search.is_some() || self.core.folder.as_os_str().is_empty() {
            return;
        }
        self.scape_note_trail(to);
        let camera = self.views.scape.camera;
        let sibling = self
            .scape_block_of_path(to)
            .filter(|&b| matches!(self.views.scape.scene.blocks[b as usize].owner, Owner::Behind(_)));
        let arrival = if let Some(b) = sibling.filter(|_| to.parent() == self.core.folder.parent()) {
            let front = self.views.scape.scene.blocks[b as usize].front();
            Some(Arrival::Into(shifted(camera, -front)))
        } else if let Ok(rel) = to.strip_prefix(&self.core.folder) {
            self.scape_platform_of(&names(rel)).map(|(b, _)| {
                let front = self.views.scape.scene.blocks[b as usize].front();
                Arrival::Into(shifted(camera, -front))
            })
        } else if let Ok(rel) = self.core.folder.strip_prefix(to) {
            let down = names(rel);
            let root = self.views.scape.scene.blocks.first().filter(|_| !down.is_empty());
            root.map(|root| Arrival::Out { camera: shifted(camera, -root.front()), down })
        } else {
            None
        };
        self.views.scape.arrival = arrival.map(|arrival| Pending { to: to.to_path_buf(), arrival });
    }

    /// Starts the flight remembered when the folder changed, once the new scene has the platform it starts from
    /// (going up, the folder may still be read: the flight waits for it).
    pub(super) fn scape_arrive(&mut self, cx: &gpui::App) {
        // One left for another folder (the tab showed it in another view) is of no use.
        let Some(pending) = self.views.scape.arrival.take().filter(|p| p.to == self.core.folder) else { return };
        let scene = &self.views.scape.scene;
        let start = match &pending.arrival {
            Arrival::Into(camera) => match scene.blocks.first() {
                Some(root) => shifted(*camera, root.front()),
                None => return,
            },
            Arrival::Out { camera, down } => match self.scape_platform_of(down) {
                Some((b, _)) => shifted(*camera, self.views.scape.scene.blocks[b as usize].front()),
                None => {
                    if self.is_loading() {
                        self.views.scape.arrival = Some(pending);
                    }
                    return;
                }
            },
        };
        let to = self.scape_overview_pose();
        let duration = crate::anim::duration(sm::ARRIVAL, &Shared::get(cx).settings);
        self.views.scape.camera = start;
        self.views.scape.flight = Some(Flight::new(start, to, crate::anim::now(), duration));
        self.views.scape.travel = None;
        // Not moved by the user: the flight keeps heading for the overview while the items stream in.
        self.views.scape.moved = false;
    }

    /// The platform in the current scene of the folder `down` names below the shown one, or of the deepest folder
    /// on the way there that the scene has, with the number of names it got through.
    pub(super) fn scape_platform_of(&self, down: &[OsString]) -> Option<(u32, usize)> {
        let (first, rest) = down.split_first()?;
        let scene = &self.views.scape.scene;
        let row_named = |row: u32| {
            self.core
                .view
                .get(row as usize)
                .is_some_and(|&i| self.core.listing.os_name(i as usize) == first.as_os_str())
        };
        let mut found =
            scene.blocks.iter().position(|b| b.is_platform() && matches!(b.owner, Owner::Row(r) if row_named(r)))?
                as u32;
        let mut depth = 1;
        let Some(tree) = self.views.scape.tree.as_deref() else { return Some((found, depth)) };
        let mut node = (0..tree.tops).find(|&n| tree.os_name(n) == first.as_os_str());
        for name in rest {
            let child = node.and_then(|n| {
                tree.children(n).find(|&c| tree.nodes[c as usize].is_folder() && tree.os_name(c) == name.as_os_str())
            });
            match child.and_then(|c| self.views.scape.block_of_node(c)) {
                Some(b) => (found, node, depth) = (b, child, depth + 1),
                None => break,
            }
        }
        Some((found, depth))
    }
}
