//! The lit trail in the landscape: every step the camera flew between a folder and one of its subfolders (down,
//! up, or to a sibling through the parent; in the FSN view also every wire ridden along) stays softly lit on the
//! road between them like a breadcrumb trail, for as long as the tab lives. The steps are kept as folder pairs; each
//! scene finds the roads between them again.

use super::Sight;
use crate::theme as sm;
use filemar_scenes::scape;
use filemar_scenes::scape::Vec3;
use filemar_view::view_cx::ViewRead;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Trail {
    /// Steps taken in this tab (folder, subfolder), oldest first.
    steps: Vec<(PathBuf, PathBuf)>,
    /// The lines lighting them in the current scene.
    pub(crate) lines: Vec<(Vec3, Vec3)>,
}

/// The steps from `upper` down to `lower` below it, one per level.
fn steps_down(upper: &Path, lower: &Path, out: &mut Vec<(PathBuf, PathBuf)>) {
    let mut p = lower;
    while p != upper {
        let Some(parent) = p.parent() else { break };
        out.push((parent.to_path_buf(), p.to_path_buf()));
        p = parent;
    }
}

impl Trail {
    /// The camera flies from the shown folder `from` to `to`: the steps on the way join the trail.
    pub(super) fn note_trail(&mut self, from: &Path, to: &Path) {
        let mut steps = Vec::new();
        if to.starts_with(from) {
            steps_down(from, to, &mut steps);
        } else if from.starts_with(to) {
            steps_down(to, from, &mut steps);
        } else if let (Some(a), Some(b)) = (from.parent(), to.parent())
            && a == b
        {
            steps.push((a.to_path_buf(), from.to_path_buf()));
            steps.push((a.to_path_buf(), to.to_path_buf()));
        }
        for (folder, sub) in steps {
            self.note_step(folder, sub);
        }
    }

    /// The step between `folder` and its subfolder `sub` joins the trail (the lines follow at the next rebuild).
    pub(super) fn note_step(&mut self, folder: PathBuf, sub: PathBuf) {
        let trail = &mut self.steps;
        let step = (folder, sub);
        if !trail.contains(&step) {
            trail.push(step);
        }
        let over = trail.len().saturating_sub(sm::TRAIL_MAX);
        trail.drain(..over);
    }

    /// Finds the trail's roads in the rebuilt scene.
    pub(super) fn rebuilt(&mut self, vcx: &ViewRead<'_>, sight: Sight<'_>) {
        self.lines.clear();
        for (folder, sub) in &self.steps {
            let (Some(parent), Some(child)) = (sight.block_of_path(vcx, folder), sight.block_of_path(vcx, sub)) else {
                continue;
            };
            let scene = &sight.stage.scene;
            let Some((road, points)) = scape::leg(scene, child) else { continue };
            if scene.roads()[road as usize].parent == parent {
                self.lines.extend(points.windows(2).map(|w| (w[0], w[1])));
            }
        }
    }
}
