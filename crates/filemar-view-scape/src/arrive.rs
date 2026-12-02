//! Flights between folders in the landscape. Going into a subfolder whose platform is in the scene (a double click,
//! Enter, the address bar) builds the new scene with that platform as its root in the same place and flies the
//! camera from where it was to the new overview; going up to a folder above (Up, Back, a breadcrumb) puts the
//! platform of the folder left behind where the old root stood and flies back out; going to a sibling in the
//! hinterland flies into its platform like into a subfolder's. Other moves place the camera at the overview at
//! once, and with reduced motion every flight arrives at once. Every such move joins the lit trail.

use super::camera::overview_pose;
use super::sight::names;
use super::{FSN, Scape, Sight, is_landscape};
use crate::theme as sm;
use filemar_scenes::scape::Camera;
use filemar_scenes::scape::Owner;
use filemar_scenes::scape::Vec3;
use filemar_view::view_cx::ViewMut;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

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

/// `camera` moved by `offset` on the ground.
fn shifted(camera: Camera, offset: Vec3) -> Camera {
    Camera { pos: camera.pos + offset, ..camera }
}

impl Scape {
    /// The list is about to show `to`: remembers how the camera stands to the platform of `to` (or, going up, to
    /// the shown folder's own platform) while the scene still shows the folder being left.
    pub(super) fn leaving(&mut self, vcx: &mut ViewMut<'_>, to: &Path) {
        self.rig.arrival = None;
        let key = self.key(&vcx.read());
        let current = self.stage.is_current(key) && self.placed.folder == vcx.core.folder();
        // Search results come from many folders: their platforms are no subfolders of the shown one.
        if !is_landscape(&vcx.read()) || !current || vcx.in_search() || vcx.core.folder().as_os_str().is_empty() {
            return;
        }
        self.fx.trail.note_trail(vcx.core.folder(), to);
        let camera = self.rig.camera;
        let (sight, scene) = (Sight { stage: &self.stage, survey: &self.survey }, &self.stage.scene);
        let vcx = &vcx.read();
        let sibling =
            sight.block_of_path(vcx, to).filter(|&b| matches!(scene.blocks()[b as usize].owner, Owner::Behind(_)));
        let arrival = if let Some(b) = sibling.filter(|_| to.parent() == vcx.core.folder().parent()) {
            let front = scene.blocks()[b as usize].front();
            Some(Arrival::Into(shifted(camera, -front)))
        } else if let Ok(rel) = to.strip_prefix(vcx.core.folder()) {
            sight.platform_of(vcx, &names(rel)).map(|(b, _)| {
                let front = scene.blocks()[b as usize].front();
                Arrival::Into(shifted(camera, -front))
            })
        } else if let Ok(rel) = vcx.core.folder().strip_prefix(to) {
            let down = names(rel);
            let root = scene.blocks().first().filter(|_| !down.is_empty());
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
        let (sight, scene) = (Sight { stage: &self.stage, survey: &self.survey }, &self.stage.scene);
        let start = match &pending.arrival {
            Arrival::Into(camera) => match scene.blocks().first() {
                Some(root) => shifted(*camera, root.front()),
                None => return,
            },
            Arrival::Out { camera, down } => match sight.platform_of(&vcx.read(), down) {
                Some((b, _)) => shifted(*camera, scene.blocks()[b as usize].front()),
                None => {
                    if vcx.is_loading() {
                        self.rig.arrival = Some(pending);
                    }
                    return;
                }
            },
        };
        let to = overview_pose(scene, self.paint.area, vcx.core.mode() == FSN);
        let duration = filemar_ui_base::anim::duration(sm::ARRIVAL, vcx.host().settings(cx));
        self.rig.arrive(start, to, duration);
    }
}
