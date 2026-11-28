//! The arrow keys of the FSN view: steps from one object of a scene to the next through the tree. A box steps
//! through its platform's field like through a page (left and right in reading order, up into the depth row by row);
//! out of the field's back row it goes on to the first subfolder, out of its front row onto its own platform. A
//! platform steps left and right to its siblings, up into its field's front row (a folder without files: to its
//! first subfolder) and down to its parent's platform. A whole level (Page Up, Page Down) goes straight to the
//! first subfolder or to the parent.

use super::scene::{Group, Scene};

/// An arrow key's step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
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

impl Scene {
    /// The block one `step` away from block `from` (`None`: nothing lies that way).
    pub fn step(&self, from: u32, step: Step) -> Option<u32> {
        let g = *self.group_of(from)?;
        let platform = g.first;
        let files = g.end - g.first - 1;
        let cols = self.field_cols(&g);
        let front_row = files.saturating_sub(1) / cols;
        if from == platform {
            return match step {
                Step::Left | Step::Right => self.sibling(platform, step == Step::Right),
                Step::Up if files > 0 => Some(platform + 1 + front_row * cols),
                Step::Up | Step::LevelUp => self.first_child(platform),
                Step::Down | Step::LevelDown => self.parent_platform(platform),
            };
        }
        let i = from - platform - 1;
        let row = i / cols;
        match step {
            Step::Left => i.checked_sub(1).map(|j| platform + 1 + j),
            Step::Right => (i + 1 < files).then_some(from + 1),
            Step::Up if row > 0 => Some(from - cols),
            Step::Up | Step::LevelUp => self.first_child(platform),
            Step::Down if row < front_row => Some(platform + 1 + (i + cols).min(files - 1)),
            Step::Down => Some(platform),
            Step::LevelDown => self.parent_platform(platform),
        }
    }

    /// The platform of the folder whose road leads to platform `platform`.
    pub(crate) fn parent_platform(&self, platform: u32) -> Option<u32> {
        let (road, _) = self.member_of(platform)?;
        Some(self.roads[road as usize].parent)
    }

    /// The road along which platform `platform` stands, and its index among the road's members.
    fn member_of(&self, platform: u32) -> Option<(u32, usize)> {
        (0..self.roads.len() as u32).find_map(|r| {
            let members = self.road_members(r);
            members.binary_search_by_key(&platform, |m| m.block).ok().map(|i| (r, i))
        })
    }

    fn first_child(&self, platform: u32) -> Option<u32> {
        self.road_of(platform).and_then(|r| self.road_members(r).first()).map(|m| m.block)
    }

    /// The platform before (or `next`: after) platform `platform` along its parent's road.
    fn sibling(&self, platform: u32, next: bool) -> Option<u32> {
        let (road, i) = self.member_of(platform)?;
        let j = if next { i.checked_add(1)? } else { i.checked_sub(1)? };
        self.road_members(road).get(j).map(|m| m.block)
    }

    /// Columns of group `g`'s field: the boxes of its back row (the first ones) stand at the same depth.
    fn field_cols(&self, g: &Group) -> u32 {
        let Some(first) = self.blocks.get(g.first as usize + 1).filter(|_| g.end > g.first + 1) else { return 1 };
        let z = first.aabb.min.z;
        let same =
            self.blocks[g.first as usize + 1..g.end as usize].iter().take_while(|b| (b.aabb.min.z - z).abs() < 0.01);
        (same.count() as u32).max(1)
    }
}
