//! The landscape's geometry: the shown folder is a platform with its files as blocks on it (height = log of the
//! size), the platform as thick as the log of everything in and below it as far as read; its subfolders are platforms further back, in rows, linked by lines on the ground, and theirs behind
//! them. Built once per change of the shown items or of the scan, never per frame. A group is one platform with
//! its blocks and their bounds, so culling and picking test a whole platform first. The lines from one folder to
//! its subfolders form a road, which the user can pick to see the subfolders' names along it. Every block has a
//! patina from its age (a folder: its newest change), so one look shows where work happened lately.

use super::class::FileClass;
use super::math::{Aabb, Vec3, vec3};
use super::scan::{NodeKind, Tree};
use std::collections::HashMap;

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
/// Space between a folder's rows of subfolders and the spine left of them that joins the rows' lanes.
const SPINE_GAP: f32 = 1.5;
/// Files of the shown folder placed at most (a 64 × 64 field); the rest is counted as not shown.
pub(crate) const MAX_ROOT_FILES: usize = 4096;
/// Subfolder platforms of the shown folder at most.
pub const MAX_ROOT_DIRS: usize = 256;

/// Whom a block stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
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
pub enum Look {
    /// `read`: its contents are shown (false: not read, an empty platform).
    Platform {
        read: bool,
    },
    File(FileClass),
}

#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub aabb: Aabb,
    pub owner: Owner,
    pub look: Look,
    /// How old it looks: 0 (changed just now) to 1 (years ago), see [`patina`].
    pub patina: f32,
    /// Hidden, link, no access, another file system (`scan::Node::HIDDEN` …).
    pub flags: u8,
}

impl Block {
    pub fn is_platform(&self) -> bool {
        matches!(self.look, Look::Platform { .. })
    }

    /// The middle of its front edge on the ground (a platform's place when the camera moves between folders).
    pub fn front(&self) -> Vec3 {
        vec3((self.aabb.min.x + self.aabb.max.x) * 0.5, 0.0, self.aabb.max.z)
    }

    /// Where its label stands: in front of a platform, on top of a file.
    pub fn label_anchor(&self) -> Vec3 {
        let (lo, hi) = (self.aabb.min, self.aabb.max);
        let cx = (lo.x + hi.x) * 0.5;
        if self.is_platform() { vec3(cx, hi.y, hi.z + 0.4) } else { vec3(cx, hi.y + 0.15, (lo.z + hi.z) * 0.5) }
    }
}

/// One platform (its first block) with the blocks on it.
#[derive(Clone, Copy, Debug)]
pub struct Group {
    pub bounds: Aabb,
    pub first: u32,
    pub end: u32,
    /// Entries of the folder not shown (limits, hidden items).
    pub more: u32,
    /// Bytes in the folder and below as far as read (`None`: not read), and whether that is exact (else it is a
    /// lower bound: levels, limits or hidden items left something out).
    pub size: Option<u64>,
    pub exact: bool,
}

/// An item of the shown folder, in the order of the shown items.
#[derive(Clone, Copy, Debug)]
pub struct RootEntry<'a> {
    pub name: &'a str,
    /// Bytes of a file; of a folder, its calculated total (0: not calculated).
    pub size: u64,
    /// Last write time, seconds since the Unix epoch (0 = unknown).
    pub modified: i64,
    pub folder: bool,
    /// Hidden or a link (`scan::Node::HIDDEN` …).
    pub flags: u8,
}

/// The shown items, read on demand: building a scene looks at every item's kind but reads names and sizes only
/// of the items it places (a 100k folder places at most 4,096 files and 256 folders).
pub trait RootEntries {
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
        self[row].folder
    }
    fn entry(&self, row: usize) -> RootEntry<'_> {
        self[row]
    }
}

/// A straight line on the ground, part of road `road`; `dashed` leads to a link or another file system.
#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub a: Vec3,
    pub b: Vec3,
    pub road: u32,
    pub dashed: bool,
}

/// The lines from a folder's platform to its subfolders' platforms: a stub back to the first row's lane, one lane
/// per row of subfolders, a stub from the lane to each of them and, with several rows, a spine left of the rows
/// joining their lanes. Its links and members are consecutive in [`Scene::links`] and [`Scene::members`].
#[derive(Clone, Copy, Debug)]
pub struct Road {
    /// The folder's platform block.
    pub parent: u32,
    pub(super) links: (u32, u32),
    pub(super) members: (u32, u32),
}

/// A subfolder along a road: its platform block, where its name stands on the road (on its stub) and its way from
/// the folder's platform (points on the ground in [`Scene::ways`], the last at the front of its platform).
#[derive(Clone, Copy, Debug)]
pub struct Member {
    pub block: u32,
    pub sign: Vec3,
    pub(super) way: (u32, u32),
}

#[derive(Default, Debug)]
pub struct Scene {
    pub blocks: Vec<Block>,
    pub groups: Vec<Group>,
    pub links: Vec<Link>,
    pub roads: Vec<Road>,
    pub members: Vec<Member>,
    /// The points of the members' ways.
    pub(super) ways: Vec<Vec3>,
    /// The cut wire stubs at the back of pruned folders (FSN view).
    pub stubs: Vec<Stub>,
}

/// A short wire cut off at the back of a pruned folder's platform `platform`, from `a` to `b` on the ground.
#[derive(Clone, Copy, Debug)]
pub struct Stub {
    pub platform: u32,
    pub a: Vec3,
    pub b: Vec3,
}

/// A folder to place: the block owner of its platform and the scan node with its contents.
#[derive(Clone, Copy)]
pub(super) struct Dir {
    pub(super) owner: Owner,
    pub(super) node: Option<u32>,
}

/// What a folder's platform shows: its size as far as read and its newest change.
#[derive(Clone, Copy, Default)]
pub(super) struct Facts {
    pub(super) size: Option<u64>,
    pub(super) exact: bool,
    pub(super) modified: i64,
}

struct Measure {
    facts: Facts,
    /// The platform's thickness.
    h: f32,
    w: f32,
    d: f32,
    cols: usize,
    sub_w: f32,
    /// Width of the widest row of children (their subtrees).
    rows_w: f32,
    children: Vec<(Dir, Measure)>,
    /// Children per row behind the platform.
    per_row: usize,
}

pub(super) struct Ctx<'a, E: ?Sized> {
    pub(super) entries: &'a E,
    /// Files among the shown items (all of them, placed or not).
    root_files: usize,
    pub(super) tree: Option<&'a Tree>,
    /// Scan node of each of the shown folder's subfolders (by name).
    tops: HashMap<&'a str, u32>,
    /// Now, seconds since the Unix epoch (for the patina).
    pub(super) now: i64,
}

impl Scene {
    /// The landscape of the shown items `entries`, with the subfolder scan `tree` where it is ready, aged as of
    /// `now` (seconds since the Unix epoch).
    pub fn build<E: RootEntries + ?Sized>(entries: &E, tree: Option<&Tree>, now: i64) -> Scene {
        let ctx = Ctx::new(entries, tree, now);
        let root = Dir { owner: Owner::Root, node: None };
        let m = ctx.measure(root);
        let mut scene = Scene::default();
        scene.place(&ctx, root, &m, 0.0, 0.0);
        scene
    }

    /// The block standing for `owner`.
    pub fn block_of(&self, owner: Owner) -> Option<u32> {
        self.blocks.iter().position(|b| b.owner == owner).map(|i| i as u32)
    }

    /// The nearest block hit by the ray from `origin` along `dir` (normalized).
    pub fn pick(&self, origin: Vec3, dir: Vec3) -> Option<u32> {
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
    pub fn road_of(&self, parent: u32) -> Option<u32> {
        self.roads.iter().position(|r| r.parent == parent).map(|i| i as u32)
    }

    pub(crate) fn road_links(&self, road: u32) -> &[Link] {
        let (a, b) = self.roads[road as usize].links;
        &self.links[a as usize..b as usize]
    }

    /// The subfolders along `road`, by block (ascending).
    pub fn road_members(&self, road: u32) -> &[Member] {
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
    pub fn way(&self, m: &Member) -> &[Vec3] {
        &self.ways[m.way.0 as usize..m.way.1 as usize]
    }

    /// Stores a member's way, returning its range in [`Scene::ways`].
    pub(super) fn add_way(&mut self, points: &[Vec3]) -> (u32, u32) {
        let start = self.ways.len() as u32;
        self.ways.extend_from_slice(points);
        (start, self.ways.len() as u32)
    }

    /// The group whose platform is block `block`'s platform.
    pub fn group_of(&self, block: u32) -> Option<&Group> {
        let i = self.groups.partition_point(|g| g.end <= block);
        self.groups.get(i).filter(|g| g.first <= block)
    }

    fn place<E: RootEntries + ?Sized>(&mut self, ctx: &Ctx<E>, dir: Dir, m: &Measure, cx: f32, near: f32) {
        let min = vec3(cx - m.w / 2.0, 0.0, near - m.d);
        let max = vec3(cx + m.w / 2.0, m.h, near);
        let read = dir.owner == Owner::Root
            || dir.node.is_some_and(|n| {
                ctx.tree.is_some_and(|t| t.nodes()[n as usize].kind != NodeKind::Folder { read: false })
            });
        let first = self.blocks.len() as u32;
        let platform = Aabb { min, max };
        let aged = patina(m.facts.modified, ctx.now);
        let (look, flags) = (Look::Platform { read }, ctx.flags(dir));
        self.blocks.push(Block { aabb: platform, owner: dir.owner, look, patina: aged, flags });
        let mut bounds = platform;
        let mut i = 0;
        ctx.files(dir, |owner, size, modified, class, flags| {
            let (col, row) = (i % m.cols, i / m.cols);
            let x = min.x + MARGIN + CELL * (col as f32 + 0.5);
            let z = min.z + MARGIN + CELL * (row as f32 + 0.5);
            let h = file_height(size);
            let aabb = Aabb {
                min: vec3(x - BLOCK / 2.0, m.h, z - BLOCK / 2.0),
                max: vec3(x + BLOCK / 2.0, m.h + h, z + BLOCK / 2.0),
            };
            bounds = bounds.union(&aabb);
            let aged = patina(modified, ctx.now);
            self.blocks.push(Block { aabb, owner, look: Look::File(class), patina: aged, flags });
            i += 1;
        });
        let more = ctx.more(dir);
        let (size, exact) = (m.facts.size, m.facts.exact);
        self.groups.push(Group { bounds, first, end: self.blocks.len() as u32, more, size, exact });

        if m.children.is_empty() {
            return;
        }
        // Lines and members are collected first, so a road's own ones stay together although its subfolders
        // place theirs in between.
        let mut lines = Vec::with_capacity(m.children.len() + 4);
        let mut members = Vec::with_capacity(m.children.len());
        // Rows behind the first are reached by the spine: a line through the first row would cross its subtrees.
        let spine = (m.children.len() > m.per_row).then(|| cx - m.rows_w / 2.0 - SPINE_GAP);
        let mut lanes: Option<(f32, f32)> = None;
        let mut far = min.z;
        let (start, lane0) = (vec3(cx, LINK_Y, min.z), min.z - LEVEL_GAP / 2.0);
        for (k, row) in m.children.chunks(m.per_row.max(1)).enumerate() {
            let row_near = far - LEVEL_GAP;
            let lane = row_near + LEVEL_GAP / 2.0;
            let width = row.iter().map(|(_, c)| c.sub_w).sum::<f32>() + SIBLING_GAP * (row.len() - 1) as f32;
            let mut x = cx - width / 2.0;
            let (mut lo, mut hi) = if k == 0 {
                lines.push([vec3(cx, LINK_Y, far), vec3(cx, LINK_Y, lane)]);
                (cx, cx)
            } else {
                (f32::INFINITY, f32::NEG_INFINITY)
            };
            if let Some(s) = spine {
                lo = lo.min(s);
            }
            let mut row_far = row_near;
            for (child, cm) in row {
                let child_cx = x + cm.sub_w / 2.0;
                lines.push([vec3(child_cx, LINK_Y, lane), vec3(child_cx, LINK_Y, row_near)]);
                let sign = vec3(child_cx, LINK_Y, (lane + row_near) * 0.5);
                let mut way = vec![start, vec3(cx, LINK_Y, lane0)];
                if let Some(s) = spine.filter(|_| k > 0) {
                    way.extend([vec3(s, LINK_Y, lane0), vec3(s, LINK_Y, lane)]);
                }
                way.extend([vec3(child_cx, LINK_Y, lane), vec3(child_cx, LINK_Y, row_near)]);
                let way = self.add_way(&way);
                members.push(Member { block: self.blocks.len() as u32, sign, way });
                (lo, hi) = (lo.min(child_cx), hi.max(child_cx));
                let before = self.blocks.len();
                self.place(ctx, *child, cm, child_cx, row_near);
                row_far = self.blocks[before..].iter().fold(row_far, |z, b| z.min(b.aabb.min.z));
                x += cm.sub_w + SIBLING_GAP;
            }
            lines.push([vec3(lo, LINK_Y, lane), vec3(hi, LINK_Y, lane)]);
            lanes = Some(lanes.map_or((lane, lane), |(first, _)| (first, lane)));
            far = row_far;
        }
        if let (Some(s), Some((first, last))) = (spine, lanes) {
            lines.push([vec3(s, LINK_Y, first), vec3(s, LINK_Y, last)]);
        }
        let road = self.roads.len() as u32;
        let links = (self.links.len() as u32, (self.links.len() + lines.len()) as u32);
        self.links.extend(lines.into_iter().map(|[a, b]| Link { a, b, road, dashed: false }));
        let member_range = (self.members.len() as u32, (self.members.len() + members.len()) as u32);
        self.members.extend(members);
        self.roads.push(Road { parent: first, links, members: member_range });
    }
}

impl<'a, E: RootEntries + ?Sized> Ctx<'a, E> {
    pub(super) fn new(entries: &'a E, tree: Option<&'a Tree>, now: i64) -> Self {
        let tops = tree.map_or_else(HashMap::new, |t| (0..t.tops()).map(|n| (t.name(n), n)).collect());
        let root_files = (0..entries.count()).filter(|&row| !entries.is_folder(row)).count();
        Ctx { entries, root_files, tree, tops, now }
    }

    /// Calls `f` with each file of `dir` placed on its platform: owner, size, last write time, class, flags.
    pub(super) fn files(&self, dir: Dir, mut f: impl FnMut(Owner, u64, i64, FileClass, u8)) {
        match (dir.owner, dir.node, self.tree) {
            (Owner::Root, _, _) => {
                let rows = (0..self.entries.count()).filter(|&row| !self.entries.is_folder(row)).take(MAX_ROOT_FILES);
                for row in rows {
                    let e = self.entries.entry(row);
                    f(Owner::Row(row as u32), e.size, e.modified, FileClass::of_name(e.name), e.flags);
                }
            }
            (_, Some(node), Some(t)) => {
                let n = &t.nodes()[node as usize];
                for c in n.first..n.first + n.files {
                    let child = &t.nodes()[c as usize];
                    if let NodeKind::File(class) = child.kind {
                        f(Owner::Node(c), child.size, child.modified, class, child.flags);
                    }
                }
            }
            _ => {}
        }
    }

    /// The flags of folder `dir`'s platform: the shown item's (hidden, link) and the scan's (no access, another
    /// file system).
    pub(super) fn flags(&self, dir: Dir) -> u8 {
        let item = match dir.owner {
            Owner::Row(row) => self.entries.entry(row as usize).flags,
            _ => 0,
        };
        item | dir.node.zip(self.tree).map_or(0, |(n, t)| t.nodes()[n as usize].flags)
    }

    /// The size and newest change of `dir` as far as known: the root sums its items (a folder by its calculated
    /// total, else by the scan), a subfolder takes its calculated total or the scan's sum.
    pub(super) fn facts(&self, dir: Dir) -> Facts {
        let scanned =
            |n: u32| self.tree.map(|t| &t.nodes()[n as usize]).filter(|n| n.kind != NodeKind::Folder { read: false });
        match dir.owner {
            Owner::Root => {
                let mut facts = Facts { size: Some(0), exact: true, modified: 0 };
                let mut size = 0u64;
                for row in 0..self.entries.count() {
                    let e = self.entries.entry(row);
                    facts.modified = facts.modified.max(e.modified);
                    if !e.folder || e.size > 0 {
                        size += e.size;
                        continue;
                    }
                    match self.tops.get(e.name).and_then(|&n| scanned(n)) {
                        Some(n) => {
                            size += n.size;
                            facts.exact &= n.complete;
                            facts.modified = facts.modified.max(n.modified);
                        }
                        None => facts.exact = false,
                    }
                }
                facts.size = Some(size);
                facts
            }
            Owner::Row(row) => {
                let e = self.entries.entry(row as usize);
                let node = dir.node.and_then(scanned);
                let modified = e.modified.max(node.map_or(0, |n| n.modified));
                match node {
                    _ if e.size > 0 => Facts { size: Some(e.size), exact: true, modified },
                    Some(n) => Facts { size: Some(n.size), exact: n.complete, modified },
                    None => Facts { size: None, exact: false, modified },
                }
            }
            Owner::Node(n) => {
                let modified = self.tree.map_or(0, |t| t.nodes()[n as usize].modified);
                match scanned(n) {
                    Some(node) => Facts { size: Some(node.size), exact: node.complete, modified },
                    None => Facts { size: None, exact: false, modified },
                }
            }
            Owner::Behind(_) => Facts::default(),
        }
    }

    pub(super) fn file_count(&self, dir: Dir) -> usize {
        match (dir.owner, dir.node, self.tree) {
            (Owner::Root, _, _) => self.root_files.min(MAX_ROOT_FILES),
            (_, Some(node), Some(t)) => t.nodes()[node as usize].files as usize,
            _ => 0,
        }
    }

    pub(super) fn more(&self, dir: Dir) -> u32 {
        match (dir.owner, dir.node, self.tree) {
            (Owner::Root, _, _) => {
                let files = self.root_files;
                let dirs = self.entries.count() - files;
                (files.saturating_sub(MAX_ROOT_FILES) + dirs.saturating_sub(MAX_ROOT_DIRS)) as u32
            }
            (_, Some(node), Some(t)) => {
                let n = &t.nodes()[node as usize];
                n.entries.saturating_sub(n.files + n.dirs)
            }
            _ => 0,
        }
    }

    pub(super) fn subdirs(&self, dir: Dir) -> Vec<Dir> {
        match (dir.owner, dir.node, self.tree) {
            (Owner::Root, _, _) => (0..self.entries.count())
                .filter(|&row| self.entries.is_folder(row))
                .take(MAX_ROOT_DIRS)
                .map(|row| {
                    let node = self.tops.get(self.entries.entry(row).name).copied();
                    Dir { owner: Owner::Row(row as u32), node }
                })
                .collect(),
            (_, Some(node), Some(t)) => {
                let n = &t.nodes()[node as usize];
                (n.first + n.files..n.first + n.files + n.dirs)
                    .map(|c| Dir { owner: Owner::Node(c), node: Some(c) })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn measure(&self, dir: Dir) -> Measure {
        let n = self.file_count(dir);
        let cols = (n as f32).sqrt().ceil().max(1.0) as usize;
        let rows = n.div_ceil(cols).max(1);
        let w = (cols as f32 * CELL + 2.0 * MARGIN).max(MIN_PLATFORM);
        let d = (rows as f32 * CELL + 2.0 * MARGIN).max(MIN_PLATFORM);
        let children: Vec<(Dir, Measure)> = self.subdirs(dir).into_iter().map(|c| (c, self.measure(c))).collect();
        // Few children stand in one row (the classic look); many wrap into rows so the landscape stays compact.
        let per_row = ((children.len() * 2) as f32).sqrt().ceil().max(6.0) as usize;
        let rows_w = children
            .chunks(per_row)
            .map(|row| row.iter().map(|(_, c)| c.sub_w).sum::<f32>() + SIBLING_GAP * (row.len() - 1) as f32)
            .fold(0.0, f32::max);
        // Several rows keep room on both sides for the spine (both, so the folder stays centered over them).
        let spine = if children.len() > per_row { 2.0 * SPINE_GAP } else { 0.0 };
        let facts = self.facts(dir);
        let h = platform_height(facts.size);
        Measure { facts, h, w, d, cols, sub_w: w.max(rows_w + spine), rows_w, children, per_row }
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

/// The patina of something last changed at `modified` as of `now` (seconds since the Unix epoch): 0 for now (and
/// for an unknown time), rising with the logarithm of the age to 1 after five years, so the last days and weeks
/// stand apart while years blend.
pub fn patina(modified: i64, now: i64) -> f32 {
    if modified <= 0 {
        return 0.0;
    }
    let days = (now - modified).max(0) as f32 / 86_400.0;
    ((1.0 + days).log2() / (1.0 + PATINA_FULL_DAYS).log2()).clamp(0.0, 1.0)
}
