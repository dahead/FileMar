//! The arrow keys of the FSN view: steps from one object of a scene to the next through the tree. A box steps
//! through its platform's field like through a page (left and right in reading order, up into the depth row by row);
//! out of the field's back row it goes on to the first subfolder, out of its front row onto its own platform. A
//! platform steps left and right to its siblings, up into its field's front row (a folder without files: to its
//! first subfolder) and down to its parent's platform. A whole level (Page Up, Page Down) goes straight to the
//! first subfolder or to the parent.

use super::ids::BlockId;
use super::scene::{Group, Scene};
use filemar_core::step::Step as Along;

/// An arrow key's step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Left,
    Right,
    /// Into the depth.
    Up,
    /// Towards the front.
    Down,
    /// A whole level into the depth: the first subfolder.
    LevelUp,
    /// A whole level towards the front: the parent folder.
    LevelDown,
}

impl Step {
    /// The block one step away from block `from` of `scene` (`None`: nothing lies that way).
    pub(crate) fn take(self, scene: &Scene, from: BlockId) -> Option<BlockId> {
        let step = self;
        let g = *scene.group_of(from)?;
        let platform = g.platform;
        let files = g.boxes().len() as u32;
        let cols = field_cols(scene, &g);
        let front_row = files.saturating_sub(1) / cols;
        let Some(i) = g.box_of(from) else {
            return match step {
                Step::Left => sibling(scene, platform, Along::Previous),
                Step::Right => sibling(scene, platform, Along::Next),
                Step::Up if files > 0 => Some(g.box_at(front_row * cols)),
                Step::Up | Step::LevelUp => first_child(scene, platform),
                Step::Down | Step::LevelDown => parent_platform(scene, platform),
            };
        };
        let row = i / cols;
        match step {
            Step::Left => i.checked_sub(1).map(|j| g.box_at(j)),
            Step::Right => (i + 1 < files).then(|| g.box_at(i + 1)),
            Step::Up if row > 0 => Some(g.box_at(i - cols)),
            Step::Up | Step::LevelUp => first_child(scene, platform),
            Step::Down if row < front_row => Some(g.box_at((i + cols).min(files - 1))),
            Step::Down => Some(platform),
            Step::LevelDown => parent_platform(scene, platform),
        }
    }
}

/// The platform of the folder whose road leads to platform `platform`.
fn parent_platform(scene: &Scene, platform: BlockId) -> Option<BlockId> {
    let (road, _) = scene.member_of(platform)?;
    Some(scene[road].parent)
}

fn first_child(scene: &Scene, platform: BlockId) -> Option<BlockId> {
    scene.road_of(platform).and_then(|r| scene.road_members(r).first()).map(|m| m.block)
}

/// The platform one `step` from platform `platform` along its parent's road.
fn sibling(scene: &Scene, platform: BlockId, step: Along) -> Option<BlockId> {
    let (road, _) = scene.member_of(platform)?;
    let members = scene.road_members(road);
    let i = members.binary_search_by_key(&platform, |m| m.block).ok()?;
    step.from(i, members.len()).map(|j| members[j].block)
}

/// Columns of group `g`'s field: the boxes of its back row (the first ones) stand at the same depth.
fn field_cols(scene: &Scene, g: &Group) -> u32 {
    let mut boxes = g.boxes().map(|b| scene[b].aabb.min.z);
    let Some(z) = boxes.next() else { return 1 };
    1 + boxes.take_while(|bz| (bz - z).abs() < 0.01).count() as u32
}
