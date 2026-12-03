//! The landscape's geometry: the shown folder is a platform with its files as blocks on it (height = log of the
//! size), the platform as thick as the log of everything in and below it as far as read; its subfolders are platforms further back, in rows, linked by lines on the ground, and theirs behind
//! them. Built once per change of the shown items or of the scan, never per frame. A group is one platform with
//! its blocks and their bounds, so culling and picking test a whole platform first. The lines from one folder to
//! its subfolders form a road, which the user can pick to see the subfolders' names along it. Every block has a
//! patina from its age (a folder: its newest change), so one look shows where work happened lately.

use super::math::{Aabb, Vec3, vec3};
use filemar_fs::time::Timestamp;
use filemar_fs::tree::FileClass;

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
    Row(u32),
    /// A node of the subfolder scan.
    Node(u32),
    /// An entry of the hinterland behind the shown folder (`behind::Hinterland`): 0 is the parent folder.
    Behind(u32),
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
    /// Hidden, link, no access, another file system (`scan::Node::HIDDEN` …).
    pub flags: u8,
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

/// One platform (its first block) with the blocks on it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Group {
    pub bounds: Aabb,
    pub first: u32,
    pub end: u32,
    /// Entries of the folder not shown (limits, hidden items).
    pub more: u32,
    /// Bytes in the folder and below as far as read (a lower bound where levels, limits or hidden items left
    /// something out).
    pub size: KnownSize,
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
    /// Hidden or a link (`scan::Node::HIDDEN` …).
    pub flags: u8,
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
    fn is_folder(&self, row: usize) -> bool;
    fn entry(&self, row: usize) -> RootEntry<'_>;
}

impl RootEntries for [RootEntry<'_>] {
    fn count(&self) -> usize {
        self.len()
    }
    fn is_folder(&self, row: usize) -> bool {
        matches!(self[row].kind, EntryKind::Folder(_))
    }
    fn entry(&self, row: usize) -> RootEntry<'_> {
        self[row]
    }
}

/// A straight line on the ground, part of road `road`; `dashed` leads to a link or another file system.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub a: Vec3,
    pub b: Vec3,
    pub road: u32,
    pub dashed: bool,
}

/// The lines from a folder's platform to its subfolders' platforms: a stub back to the first row's lane, one lane
/// per row of subfolders, a stub from the lane to each of them and, with several rows, a spine left of the rows
/// joining their lanes. Its links and members are consecutive in [`Scene::links`] and [`Scene::members`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Road {
    /// The folder's platform block.
    pub parent: u32,
    pub links: (u32, u32),
    pub members: (u32, u32),
}

/// A subfolder along a road: its platform block, where its name stands on the road (on its stub) and its way from
/// the folder's platform (points on the ground in [`Scene::ways`], the last at the front of its platform).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Member {
    pub block: u32,
    pub sign: Vec3,
    pub way: (u32, u32),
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
    pub platform: u32,
    pub a: Vec3,
    pub b: Vec3,
}

impl Scene {
    /// The block standing for `owner`.
    pub(crate) fn block_of(&self, owner: Owner) -> Option<u32> {
        self.blocks.iter().position(|b| b.owner == owner).map(|i| i as u32)
    }

    /// The nearest block hit by the ray from `origin` along `dir` (normalized).
    pub(crate) fn pick(&self, origin: Vec3, dir: Vec3) -> Option<u32> {
        let mut best = (f32::INFINITY, None);
        for g in &self.groups {
            if !g.bounds.hit(origin, dir).is_some_and(|t| t < best.0) {
                continue;
            }
            for b in g.first..g.end {
                if let Some(t) = self.blocks[b as usize].aabb.hit(origin, dir)
                    && t < best.0
                {
                    best = (t, Some(b));
                }
            }
        }
        best.1
    }

    /// The road from the folder whose platform is block `parent`.
    pub(crate) fn road_of(&self, parent: u32) -> Option<u32> {
        self.roads.iter().position(|r| r.parent == parent).map(|i| i as u32)
    }

    pub(crate) fn road_links(&self, road: u32) -> &[Link] {
        let (a, b) = self.roads[road as usize].links;
        &self.links[a as usize..b as usize]
    }

    /// The subfolders along `road`, by block (ascending).
    pub(crate) fn road_members(&self, road: u32) -> &[Member] {
        let (a, b) = self.roads[road as usize].members;
        &self.members[a as usize..b as usize]
    }

    /// The box around `road`: its lines, the folder's platform and its subfolders' platforms.
    pub(crate) fn road_bounds(&self, road: u32) -> Aabb {
        let platform = |b: u32| self.blocks[b as usize].aabb;
        let r = &self.roads[road as usize];
        let mut bounds = platform(r.parent);
        for l in self.road_links(road) {
            bounds = bounds.with(l.a).with(l.b);
        }
        self.road_members(road).iter().fold(bounds, |acc, m| acc.union(&platform(m.block)))
    }

    /// The way of road member `m` from its folder's platform to the front of its own (points on the ground).
    pub(crate) fn way(&self, m: &Member) -> &[Vec3] {
        &self.ways[m.way.0 as usize..m.way.1 as usize]
    }

    /// Stores a member's way, returning its range in [`Scene::ways`].
    pub(super) fn add_way(&mut self, points: &[Vec3]) -> (u32, u32) {
        let start = self.ways.len() as u32;
        self.ways.extend_from_slice(points);
        (start, self.ways.len() as u32)
    }

    pub(crate) fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub(crate) fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub(crate) fn links(&self) -> &[Link] {
        &self.links
    }

    pub(crate) fn roads(&self) -> &[Road] {
        &self.roads
    }

    pub(crate) fn members(&self) -> &[Member] {
        &self.members
    }

    /// The cut wire stubs at the back of pruned folders (FSN view).
    pub(crate) fn stubs(&self) -> &[Stub] {
        &self.stubs
    }

    /// What a glide moves: blocks, groups, links and stubs (their number and order stay).
    pub(super) fn positions_mut(&mut self) -> (&mut [Block], &mut [Group], &mut [Link], &mut [Stub]) {
        (&mut self.blocks, &mut self.groups, &mut self.links, &mut self.stubs)
    }

    /// Adds `block`; returns its index.
    pub(super) fn add_block(&mut self, block: Block) -> u32 {
        self.blocks.push(block);
        self.blocks.len() as u32 - 1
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
        parent: u32,
        lines: impl ExactSizeIterator<Item = ([Vec3; 2], bool)>,
        members: Vec<Member>,
    ) {
        let road = self.roads.len() as u32;
        let links = (self.links.len() as u32, (self.links.len() + lines.len()) as u32);
        self.links.extend(lines.map(|([a, b], dashed)| Link { a, b, road, dashed }));
        let member_range = (self.members.len() as u32, (self.members.len() + members.len()) as u32);
        self.members.extend(members);
        self.roads.push(Road { parent, links, members: member_range });
    }

    /// The group whose platform is block `block`'s platform.
    pub(crate) fn group_of(&self, block: u32) -> Option<&Group> {
        let i = self.groups.partition_point(|g| g.end <= block);
        self.groups.get(i).filter(|g| g.first <= block)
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
