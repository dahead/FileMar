//! The arrow keys of the FSN view: steps from one object of a scene to the next through the tree. A box steps
//! through its platform's field like through a page (left and right in reading order, up into the depth row by row);
//! out of the field's back row it goes on to the first subfolder, out of its front row onto its own platform. A
//! platform steps left and right to its siblings, up into its field's front row (a folder without files: to its
//! first subfolder) and down to its parent's platform. A whole level (Page Up, Page Down) goes straight to the
//! first subfolder or to the parent.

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
    pub(crate) fn take(self, scene: &Scene, from: u32) -> Option<u32> {
        let step = self;
        let g = *scene.group_of(from)?;
        let platform = g.first;
        let files = g.end - g.first - 1;
        let cols = field_cols(scene, &g);
        let front_row = files.saturating_sub(1) / cols;
        if from == platform {
            return match step {
                Step::Left => sibling(scene, platform, Along::Previous),
                Step::Right => sibling(scene, platform, Along::Next),
                Step::Up if files > 0 => Some(platform + 1 + front_row * cols),
                Step::Up | Step::LevelUp => first_child(scene, platform),
                Step::Down | Step::LevelDown => parent_platform(scene, platform),
            };
        }
        let i = from - platform - 1;
        let row = i / cols;
        match step {
            Step::Left => i.checked_sub(1).map(|j| platform + 1 + j),
            Step::Right => (i + 1 < files).then_some(from + 1),
            Step::Up if row > 0 => Some(from - cols),
            Step::Up | Step::LevelUp => first_child(scene, platform),
            Step::Down if row < front_row => Some(platform + 1 + (i + cols).min(files - 1)),
            Step::Down => Some(platform),
            Step::LevelDown => parent_platform(scene, platform),
        }
    }
}

/// The platform of the folder whose road leads to platform `platform`.
fn parent_platform(scene: &Scene, platform: u32) -> Option<u32> {
    let (road, _) = member_of(scene, platform)?;
    Some(scene.roads()[road as usize].parent)
}

/// The road along which platform `platform` stands, and its index among the road's members.
fn member_of(scene: &Scene, platform: u32) -> Option<(u32, usize)> {
    (0..scene.roads().len() as u32).find_map(|r| {
        let members = scene.road_members(r);
        members.binary_search_by_key(&platform, |m| m.block).ok().map(|i| (r, i))
    })
}

fn first_child(scene: &Scene, platform: u32) -> Option<u32> {
    scene.road_of(platform).and_then(|r| scene.road_members(r).first()).map(|m| m.block)
}

/// The platform one `step` from platform `platform` along its parent's road.
fn sibling(scene: &Scene, platform: u32, step: Along) -> Option<u32> {
    let (road, i) = member_of(scene, platform)?;
    let members = scene.road_members(road);
    step.from(i, members.len()).map(|j| members[j].block)
}

/// Columns of group `g`'s field: the boxes of its back row (the first ones) stand at the same depth.
fn field_cols(scene: &Scene, g: &Group) -> u32 {
    let Some(first) = scene.blocks().get(g.first as usize + 1).filter(|_| g.end > g.first + 1) else { return 1 };
    let z = first.aabb.min.z;
    let same =
        scene.blocks()[g.first as usize + 1..g.end as usize].iter().take_while(|b| (b.aabb.min.z - z).abs() < 0.01);
    (same.count() as u32).max(1)
}
