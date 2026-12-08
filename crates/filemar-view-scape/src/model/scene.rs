//! The landscape's geometry: the shown folder is a platform with its files as blocks on it (height = log of the
//! size), the platform as thick as the log of everything in and below it as far as read; its subfolders are platforms further back, in rows, linked by lines on the ground, and theirs behind
//! them. Built once per change of the shown items or of the scan, never per frame. A group is one platform with
//! its blocks and their bounds, so culling and picking test a whole platform first. The lines from one folder to
//! its subfolders form a road, which the user can pick to see the subfolders' names along it. Every block has a
//! patina from its age (a folder: its newest change), so one look shows where work happened lately.

use super::behind::Behind;
use super::ids::{BlockId, MemberIx, RoadId, Span};
use super::math::{Aabb, Vec3, vec3};
use filemar_fs::listing::{Row, Rows};
use filemar_fs::time::Timestamp;
use filemar_fs::tree::{FileClass, NodeFlags, NodeId};
use std::ops::Index;

/// A typical platform's thickness (the camera poses look a little above it).
pub(crate) const PLATFORM_HEIGHT: f32 = 0.4;
/// Thickness of a platform of unknown size (not read) and the most any platform gets.
const MIN_PLATFORM_HEIGHT: f32 = 0.25;
const MAX_PLATFORM_HEIGHT: f32 = 2.0;
/// Thickness per decimal digit of the size in bytes (a kilobyte against a gigabyte: half a unit).
const PLATFORM_HEIGHT_PER_DIGIT: f32 = 0.17;
/// Age (days) at which the patina is complete.
const PATINA_FULL_DAYS: f32 = 1825.0;
pub(super) const CELL: f32 = 1.6;
pub(super) const BLOCK: f32 = 1.0;
pub(super) const MARGIN: f32 = 0.8;
pub(super) const MIN_PLATFORM: f32 = 3.0;
pub(super) const SIBLING_GAP: f32 = 3.0;
pub(super) const LEVEL_GAP: f32 = 10.0;
pub(super) const LINK_Y: f32 = 0.05;
/// Files of the shown folder placed at most (a 64 × 64 field); the rest is counted as not shown.
pub(crate) const MAX_ROOT_FILES: usize = 4096;
/// Subfolder platforms of the shown folder at most.
pub(crate) const MAX_ROOT_DIRS: usize = 256;

/// Whom a block stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Owner {
    /// The shown folder's own platform.
    Root,
    /// The item in this row of the shown items (a file block or a subfolder platform).
    Row(Row),
    /// A node of the subfolder scan.
    Node(NodeId),
    /// Something of the hinterland behind the shown folder.
    Behind(Behind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    /// `read`: its contents are shown (false: not read, an empty platform).
    Platform {
        read: bool,
    },
    File(FileClass),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Block {
    pub aabb: Aabb,
    pub owner: Owner,
    pub look: Look,
    /// How old it looks: 0 (changed just now) to 1 (years ago), see [`patina`].
    pub patina: f32,
    /// Hidden, link, no access, another file system.
    pub flags: NodeFlags,
}

impl Block {
    pub(crate) fn is_platform(&self) -> bool {
        matches!(self.look, Look::Platform { .. })
    }

    /// The middle of its front edge on the ground (a platform's place when the camera moves between folders).
    pub(crate) fn front(&self) -> Vec3 {
        vec3((self.aabb.min.x + self.aabb.max.x) * 0.5, 0.0, self.aabb.max.z)
    }

    /// Where its label stands: in front of a platform, on top of a file.
    pub(crate) fn label_anchor(&self) -> Vec3 {
        let (lo, hi) = (self.aabb.min, self.aabb.max);
        let cx = (lo.x + hi.x) * 0.5;
        if self.is_platform() { vec3(cx, hi.y, hi.z + 0.4) } else { vec3(cx, hi.y + 0.15, (lo.z + hi.z) * 0.5) }
    }
}

/// One platform with the blocks on it, which follow it in the scene.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Group {
    pub bounds: Aabb,
    pub platform: BlockId,
    /// The block after its last one.
    pub end: BlockId,
    /// Entries of the folder not shown (limits, hidden items).
    pub more: u32,
    /// Bytes in the folder and below as far as read (a lower bound where levels, limits or hidden items left
    /// something out).
    pub size: KnownSize,
}

impl Group {
    /// The platform and the blocks on it.
    pub(crate) fn blocks(&self) -> impl DoubleEndedIterator<Item = BlockId> + ExactSizeIterator {
        self.platform.until(self.end)
    }

    /// The blocks standing on the platform.
    pub(crate) fn boxes(&self) -> impl DoubleEndedIterator<Item = BlockId> + ExactSizeIterator {
        self.platform.plus(1).until(self.end)
    }

    /// The `i`-th block standing on the platform.
    pub(crate) fn box_at(&self, i: u32) -> BlockId {
        self.platform.plus(1 + i)
    }

    /// Which of the blocks standing on the platform `block` is (`None`: the platform itself).
    pub(crate) fn box_of(&self, block: BlockId) -> Option<u32> {
        block.since(self.platform).checked_sub(1)
    }
}

/// What is known of the bytes in a folder and below.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum KnownSize {
    /// Not read.
    #[default]
    Unknown,
    Exact(u64),
    /// At least this many: something was left out.
    AtLeast(u64),
}

impl KnownSize {
    /// A scan's total: exact when it read everything (`complete`), else a lower bound.
    pub(crate) fn scanned(bytes: u64, complete: bool) -> KnownSize {
        if complete { KnownSize::Exact(bytes) } else { KnownSize::AtLeast(bytes) }
    }

    pub(crate) fn bytes(self) -> Option<u64> {
        match self {
            KnownSize::Unknown => None,
            KnownSize::Exact(bytes) | KnownSize::AtLeast(bytes) => Some(bytes),
        }
    }

    /// Both together: exact only when both are, and a lower bound when either is not known.
    pub(crate) fn plus(self, other: KnownSize) -> KnownSize {
        match (self, other) {
            (KnownSize::Unknown, KnownSize::Unknown) => KnownSize::Unknown,
            (KnownSize::Exact(a), KnownSize::Exact(b)) => KnownSize::Exact(a + b),
            (a, b) => KnownSize::AtLeast(a.bytes().unwrap_or(0) + b.bytes().unwrap_or(0)),
        }
    }
}

/// An item of the shown folder, in the order of the shown items.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RootEntry<'a> {
    pub name: &'a str,
    pub kind: EntryKind,
    /// Last write time, if known.
    pub modified: Option<Timestamp>,
    /// Hidden or a link.
    pub flags: NodeFlags,
}

/// What an item of the shown folder is, with what is known of its size.
#[derive(Clone, Copy, Debug)]
pub(crate) enum EntryKind {
    /// A file of this many bytes.
    File(u64),
    /// A folder with its calculated total (`None`: not calculated).
    Folder(Option<u64>),
}

impl EntryKind {
    /// The bytes of a file, or of a folder whose total was calculated.
    pub(crate) fn bytes(self) -> Option<u64> {
        match self {
            EntryKind::File(bytes) => Some(bytes),
            EntryKind::Folder(total) => total,
        }
    }
}

/// The shown items, read on demand: building a scene looks at every item's kind but reads names and sizes only
/// of the items it places (a 100k folder places at most 4,096 files and 256 folders).
pub(crate) trait RootEntries {
    /// Number of shown items.
    fn count(&self) -> usize;
    fn is_folder(&self, row: Row) -> bool;
    fn entry(&self, row: Row) -> RootEntry<'_>;

    /// The rows of the shown items.
    fn rows(&self) -> Rows {
        Rows::all(self.count())
    }
}

impl RootEntries for [RootEntry<'_>] {
    fn count(&self) -> usize {
        self.len()
    }
    fn is_folder(&self, row: Row) -> bool {
        matches!(self[row.as_usize()].kind, EntryKind::Folder(_))
    }
    fn entry(&self, row: Row) -> RootEntry<'_> {
        self[row.as_usize()]
    }
}

/// A straight line on the ground, part of road `road`; `dashed` leads to a link or another file system.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub a: Vec3,
    pub b: Vec3,
    pub road: RoadId,
    pub dashed: bool,
}

/// The lines from a folder's platform to its subfolders' platforms: a stub back to the first row's lane, one lane
/// per row of subfolders, a stub from the lane to each of them and, with several rows, a spine left of the rows
/// joining their lanes. Its links and members are consecutive in the scene's.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Road {
    /// The folder's platform.
    pub parent: BlockId,
    links: Span,
    members: Span,
}

/// A subfolder along a road: its platform, where its name stands on the road (on its stub) and its way from the
/// folder's platform (points on the ground among the scene's, the last at the front of its platform).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Member {
    pub block: BlockId,
    pub sign: Vec3,
    pub way: Span,
}

#[derive(Default, Debug)]
pub(crate) struct Scene {
    blocks: Vec<Block>,
    groups: Vec<Group>,
    links: Vec<Link>,
    roads: Vec<Road>,
    members: Vec<Member>,
    /// The points of the members' ways.
    ways: Vec<Vec3>,
    /// The cut wire stubs at the back of pruned folders (FSN view).
    stubs: Vec<Stub>,
}

/// A short wire cut off at the back of a pruned folder's platform `platform`, from `a` to `b` on the ground.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stub {
    pub platform: BlockId,
    pub a: Vec3,
    pub b: Vec3,
}

impl Index<BlockId> for Scene {
    type Output = Block;

    fn index(&self, block: BlockId) -> &Block {
        &self.blocks[block.index()]
    }
}

impl Index<RoadId> for Scene {
    type Output = Road;

    fn index(&self, road: RoadId) -> &Road {
        &self.roads[road.index()]
    }
}

impl Index<MemberIx> for Scene {
    type Output = Member;

    fn index(&self, member: MemberIx) -> &Member {
        &self.members[member.index()]
    }
}

impl Scene {
    /// The block standing for `owner`.
    pub(crate) fn block_of(&self, owner: Owner) -> Option<BlockId> {
        self.blocks.iter().position(|b| b.owner == owner).map(BlockId::new)
    }

    /// The shown folder's platform (`None`: an empty scene).
    pub(crate) fn root(&self) -> Option<&Block> {
        self.blocks.first()
    }

    /// Block `block`, if the scene has it.
    pub(crate) fn block(&self, block: BlockId) -> Option<&Block> {
        self.blocks.get(block.index())
    }

    /// The nearest block hit by the ray from `origin` along `dir` (normalized).
    pub(crate) fn pick(&self, origin: Vec3, dir: Vec3) -> Option<BlockId> {
        let mut best = (f32::INFINITY, None);
        for g in &self.groups {
            if !g.bounds.hit(origin, dir).is_some_and(|t| t < best.0) {
                continue;
            }
            for b in g.blocks() {
                if let Some(t) = self[b].aabb.hit(origin, dir)
                    && t < best.0
                {
                    best = (t, Some(b));
                }
            }
        }
        best.1
    }

    /// The road from the folder whose platform is `parent`.
    pub(crate) fn road_of(&self, parent: BlockId) -> Option<RoadId> {
        self.roads.iter().position(|r| r.parent == parent).map(RoadId::new)
    }

    /// The road `platform` is a subfolder along, and which of its members it is.
    pub(crate) fn member_of(&self, platform: BlockId) -> Option<(RoadId, MemberIx)> {
        self.road_ids().find_map(|r| {
            let span = self[r].members;
            let at = self.members[span.range()].binary_search_by_key(&platform, |m| m.block).ok()?;
            Some((r, MemberIx::new(span.range().start + at)))
        })
    }

    /// The road member `member` stands along.
    pub(crate) fn road_with(&self, member: MemberIx) -> Option<RoadId> {
        self.road_ids().find(|&r| self[r].members.range().contains(&member.index()))
    }

    pub(crate) fn road_ids(&self) -> impl Iterator<Item = RoadId> + use<> {
        (0..self.roads.len()).map(RoadId::new)
    }

    pub(crate) fn road_links(&self, road: RoadId) -> &[Link] {
        &self.links[self[road].links.range()]
    }

    /// The subfolders along `road`, by block (ascending).
    pub(crate) fn road_members(&self, road: RoadId) -> &[Member] {
        &self.members[self[road].members.range()]
    }

    /// The subfolders along `road` with their ids, by block (ascending).
    pub(crate) fn road_member_ids(&self, road: RoadId) -> impl Iterator<Item = MemberIx> + use<> {
        self[road].members.range().map(MemberIx::new)
    }

    /// The box around `road`: its lines, the folder's platform and its subfolders' platforms.
    pub(crate) fn road_bounds(&self, road: RoadId) -> Aabb {
        let mut bounds = self[self[road].parent].aabb;
        for l in self.road_links(road) {
            bounds = bounds.with(l.a).with(l.b);
        }
        self.road_members(road).iter().fold(bounds, |acc, m| acc.union(&self[m.block].aabb))
    }

    /// The way of road member `m` from its folder's platform to the front of its own (points on the ground).
    pub(crate) fn way(&self, m: &Member) -> &[Vec3] {
        &self.ways[m.way.range()]
    }

    /// Stores a member's way, returning where it lies among the scene's.
    pub(super) fn add_way(&mut self, points: &[Vec3]) -> Span {
        let span = Span::new(self.ways.len(), points.len());
        self.ways.extend_from_slice(points);
        span
    }

    pub(crate) fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The blocks with their ids.
    pub(crate) fn blocks_by_id(&self) -> impl Iterator<Item = (BlockId, &Block)> {
        self.blocks.iter().enumerate().map(|(i, b)| (BlockId::new(i), b))
    }

    /// The id the next block added gets.
    pub(super) fn next_block(&self) -> BlockId {
        BlockId::new(self.blocks.len())
    }

    pub(crate) fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub(crate) fn links(&self) -> &[Link] {
        &self.links
    }

    pub(crate) fn member_count(&self) -> usize {
        self.members.len()
    }

    /// Every road's members with their ids and the platform their road starts at.
    pub(crate) fn members_by_id(&self) -> impl Iterator<Item = (MemberIx, &Member, BlockId)> {
        self.roads.iter().flat_map(|r| r.members.range().map(|i| (MemberIx::new(i), &self.members[i], r.parent)))
    }

    /// The cut wire stubs at the back of pruned folders (FSN view).
    pub(crate) fn stubs(&self) -> &[Stub] {
        &self.stubs
    }

    /// What a glide moves: blocks, groups, links and stubs (their number and order stay).
    pub(super) fn positions_mut(&mut self) -> (&mut [Block], &mut [Group], &mut [Link], &mut [Stub]) {
        (&mut self.blocks, &mut self.groups, &mut self.links, &mut self.stubs)
    }

    /// Adds `block`; returns its id.
    pub(super) fn add_block(&mut self, block: Block) -> BlockId {
        self.blocks.push(block);
        BlockId::new(self.blocks.len() - 1)
    }

    pub(super) fn add_group(&mut self, group: Group) {
        self.groups.push(group);
    }

    pub(super) fn add_stub(&mut self, stub: Stub) {
        self.stubs.push(stub);
    }

    /// Adds the road from platform `parent` to its `members`, drawn as `lines` (each with: dashed).
    pub(super) fn add_road(
        &mut self,
        parent: BlockId,
        lines: impl ExactSizeIterator<Item = ([Vec3; 2], bool)>,
        members: Vec<Member>,
    ) {
        let road = RoadId::new(self.roads.len());
        let links = Span::new(self.links.len(), lines.len());
        self.links.extend(lines.map(|([a, b], dashed)| Link { a, b, road, dashed }));
        let member_span = Span::new(self.members.len(), members.len());
        self.members.extend(members);
        self.roads.push(Road { parent, links, members: member_span });
    }

    /// The group of the platform `block` is or stands on.
    pub(crate) fn group_of(&self, block: BlockId) -> Option<&Group> {
        self.groups.get(self.group_index(block)).filter(|g| g.platform <= block)
    }

    /// Where the group of `block` lies among the scene's groups (past their end: none holds it).
    pub(super) fn group_index(&self, block: BlockId) -> usize {
        self.groups.partition_point(|g| g.end <= block)
    }

    /// The group whose platform is `block` (`None`: `block` is not a platform).
    pub(crate) fn group_at(&self, block: BlockId) -> Option<&Group> {
        self.group_of(block).filter(|g| g.platform == block)
    }
}

/// Block height for a file of `size` bytes.
pub(crate) fn file_height(size: u64) -> f32 {
    (0.3 + ((size as f64 + 1.0).log2() as f32) * 0.2).clamp(0.3, 7.0)
}

/// Thickness of a platform holding `size` bytes (`None`: unknown, the thinnest).
pub(crate) fn platform_height(size: Option<u64>) -> f32 {
    size.map_or(MIN_PLATFORM_HEIGHT, |b| {
        let digits = (b as f64 + 1.0).log10() as f32;
        (MIN_PLATFORM_HEIGHT + digits * PLATFORM_HEIGHT_PER_DIGIT).min(MAX_PLATFORM_HEIGHT)
    })
}

/// The patina of something last changed at `modified` as of `now`: 0 for now (and for an unknown time), rising with
/// the logarithm of the age to 1 after five years, so the last days and weeks stand apart while years blend.
pub(super) fn patina(modified: Option<Timestamp>, now: Timestamp) -> f32 {
    let Some(modified) = modified else { return 0.0 };
    let days = modified.age(now).as_secs() as f32 / 86_400.0;
    ((1.0 + days).log2() / (1.0 + PATINA_FULL_DAYS).log2()).clamp(0.0, 1.0)
}
