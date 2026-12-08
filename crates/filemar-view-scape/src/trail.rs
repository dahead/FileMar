//! The lit trail in the landscape: every step the camera flew between a folder and one of its subfolders (down,
//! up, or to a sibling through the parent; in the FSN view also every wire ridden along) stays softly lit on the
//! road between them like a breadcrumb trail, for as long as the tab lives. The steps are kept as folder pairs; each
//! scene finds the roads between them again.

use super::Sight;
use crate::model;
use crate::model::Vec3;
use crate::theme as sm;
use filemar_view::view_cx::ViewRead;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Trail {
    /// Steps taken in this tab, oldest first.
    steps: Vec<TrailStep>,
    /// The lines lighting them in the current scene.
    pub(crate) lines: Vec<(Vec3, Vec3)>,
}

/// A step between a folder and one of its subfolders.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct TrailStep {
    pub(super) folder: PathBuf,
    pub(super) sub: PathBuf,
}

impl TrailStep {
    fn new(folder: &Path, sub: &Path) -> TrailStep {
        TrailStep { folder: folder.to_path_buf(), sub: sub.to_path_buf() }
    }
}

/// The steps from `upper` down to `lower` below it, one per level.
fn steps_down(upper: &Path, lower: &Path, out: &mut Vec<TrailStep>) {
    let mut p = lower;
    while p != upper {
        let Some(parent) = p.parent() else { break };
        out.push(TrailStep::new(parent, p));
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
            steps.push(TrailStep::new(a, from));
            steps.push(TrailStep::new(a, to));
        }
        for step in steps {
            self.note_step(step);
        }
    }

    /// `step` joins the trail (the lines follow at the next rebuild).
    pub(super) fn note_step(&mut self, step: TrailStep) {
        let trail = &mut self.steps;
        if !trail.contains(&step) {
            trail.push(step);
        }
        let over = trail.len().saturating_sub(sm::TRAIL_MAX);
        trail.drain(..over);
    }

    /// Finds the trail's roads in the rebuilt scene.
    pub(super) fn rebuilt(&mut self, vcx: &ViewRead<'_>, sight: Sight<'_>) {
        self.lines.clear();
        for step in &self.steps {
            let (parent, child) = (sight.block_of_path(vcx, &step.folder), sight.block_of_path(vcx, &step.sub));
            let (Some(parent), Some(child)) = (parent, child) else { continue };
            let scene = &sight.stage.scene;
            let Some(leg) = model::leg(scene, child) else { continue };
            if scene[leg.road].parent == parent {
                self.lines.extend(leg.way.windows(2).map(|w| (w[0], w[1])));
            }
        }
    }
}
