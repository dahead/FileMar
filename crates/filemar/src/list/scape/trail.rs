//! The lit trail in the landscape: every step the camera flew between a folder and one of its subfolders (down,
//! up, or to a sibling through the parent; in the FSN view also every wire ridden along) stays softly lit on the
//! road between them like a breadcrumb trail, for as long as the tab lives. The steps are kept as folder pairs; each scene finds the roads between them again.

use super::super::FileList;
use crate::theme::scape as sm;
use filemar_core::scape::math::Vec3;
use filemar_core::scape::scene::Owner;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

#[derive(Default)]
pub(super) struct Trail {
    /// Steps taken in this tab (folder, subfolder), oldest first.
    steps: Vec<(PathBuf, PathBuf)>,
    /// The lines lighting them in the current scene.
    pub lines: Vec<(Vec3, Vec3)>,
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

impl FileList {
    /// The camera flies from the shown folder to `to`: the steps on the way join the trail.
    pub(super) fn scape_note_trail(&mut self, to: &Path) {
        let from = self.core.folder.clone();
        let mut steps = Vec::new();
        if to.starts_with(&from) {
            steps_down(&from, to, &mut steps);
        } else if from.starts_with(to) {
            steps_down(to, &from, &mut steps);
        } else if let (Some(a), Some(b)) = (from.parent(), to.parent())
            && a == b
        {
            steps.push((a.to_path_buf(), from.clone()));
            steps.push((a.to_path_buf(), to.to_path_buf()));
        }
        for (folder, sub) in steps {
            self.scape_note_step(folder, sub);
        }
    }

    /// The step between `folder` and its subfolder `sub` joins the trail (the lines follow at the next rebuild).
    pub(super) fn scape_note_step(&mut self, folder: PathBuf, sub: PathBuf) {
        let trail = &mut self.views.scape.trail.steps;
        let step = (folder, sub);
        if !trail.contains(&step) {
            trail.push(step);
        }
        let over = trail.len().saturating_sub(sm::TRAIL_MAX);
        trail.drain(..over);
    }

    /// Finds the trail's roads in the rebuilt scene.
    pub(super) fn scape_trail_rebuilt(&mut self) {
        let mut lines = std::mem::take(&mut self.views.scape.trail.lines);
        lines.clear();
        for (folder, sub) in &self.views.scape.trail.steps {
            let (Some(parent), Some(child)) = (self.scape_block_of_path(folder), self.scape_block_of_path(sub)) else {
                continue;
            };
            let scene = &self.views.scape.scene;
            let Some((road, points)) = scene.leg(child) else { continue };
            if scene.roads[road as usize].parent == parent {
                lines.extend(points.windows(2).map(|w| (w[0], w[1])));
            }
        }
        self.views.scape.trail.lines = lines;
    }

    /// The platform of folder `path` in the scene: the shown folder, a folder below it, the parent or a sibling.
    pub(super) fn scape_block_of_path(&self, path: &Path) -> Option<u32> {
        let scene = &self.views.scape.scene;
        if let Ok(rel) = path.strip_prefix(&self.core.folder) {
            let names: Vec<OsString> = rel
                .components()
                .filter_map(|c| match c {
                    Component::Normal(n) => Some(n.to_owned()),
                    _ => None,
                })
                .collect();
            if names.is_empty() {
                return (!scene.blocks.is_empty()).then_some(0);
            }
            return self.scape_platform_of(&names).filter(|&(_, depth)| depth == names.len()).map(|(b, _)| b);
        }
        let h = self.views.scape.behind.as_deref()?;
        if path == h.parent {
            return scene.block_of(Owner::Behind(0));
        }
        let sibling = h.sibling(path.file_name()?).filter(|_| path.parent() == Some(h.parent.as_path()))?;
        scene.block_of(Owner::Behind(sibling))
    }
}
