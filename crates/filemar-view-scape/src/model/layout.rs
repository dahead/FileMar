//! The landscape's layout: the shown folder's platform with its files as blocks, its subfolders' platforms in rows
//! behind it, theirs behind them, measured first (every subtree's width) and then placed, all of it written into a
//! [`Scene`].

use super::math::{Aabb, vec3};
use super::scene::{
    BLOCK, Block, CELL, Group, LEVEL_GAP, LINK_Y, Look, MARGIN, MAX_ROOT_DIRS, MAX_ROOT_FILES, MIN_PLATFORM, Member,
    Owner, RootEntries, SIBLING_GAP, Scene, file_height, patina, platform_height,
};
use super::scene::{EntryKind, KnownSize};
use filemar_fs::listing::Ext;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::FileClass;
use filemar_fs::tree::{Node, NodeFlags, NodeId, NodeKind, Tree};
use std::collections::HashMap;

/// Space between a folder's rows of subfolders and the spine left of them that joins the rows' lanes.
const SPINE_GAP: f32 = 1.5;

/// A folder to place: the block owner of its platform and where its contents come from.
#[derive(Clone, Copy)]
pub(super) struct Dir<'a> {
    pub(super) owner: Owner,
    pub(super) source: DirSource<'a>,
}

/// Where a folder's contents come from.
#[derive(Clone, Copy)]
pub(super) enum DirSource<'a> {
    /// The shown items: the shown folder itself.
    Shown,
    /// A node of the subfolder scan.
    Scanned { tree: &'a Tree, node: NodeId },
    /// The scan has not reached it: an empty platform.
    Unscanned,
}

impl<'a> DirSource<'a> {
    /// The scan's node of a subfolder, where the scan `tree` is ready and has it.
    fn of_node(tree: Option<&'a Tree>, node: Option<NodeId>) -> DirSource<'a> {
        match tree.zip(node) {
            Some((tree, node)) => DirSource::Scanned { tree, node },
            None => DirSource::Unscanned,
        }
    }

    /// The scan's node.
    fn node(self) -> Option<&'a Node> {
        match self {
            DirSource::Scanned { tree, node } => Some(&tree[node]),
            DirSource::Shown | DirSource::Unscanned => None,
        }
    }

    /// The scan's node, if the scan read the folder.
    fn read_node(self) -> Option<&'a Node> {
        self.node().filter(|n| n.is_read())
    }

    /// Whether the folder's contents are known: the shown folder's are, a scanned one's once it was read.
    pub(super) fn is_read(self) -> bool {
        match self {
            DirSource::Shown => true,
            DirSource::Scanned { tree, node } => tree[node].is_read(),
            DirSource::Unscanned => false,
        }
    }
}

/// What a folder's platform shows: its size as far as read and its newest change.
#[derive(Clone, Copy, Default)]
pub(super) struct Facts {
    pub(super) size: KnownSize,
    pub(super) modified: Option<Timestamp>,
}

struct Measure<'a> {
    facts: Facts,
    /// The platform's thickness.
    h: f32,
    w: f32,
    d: f32,
    cols: usize,
    sub_w: f32,
    /// Width of the widest row of children (their subtrees).
    rows_w: f32,
    children: Vec<(Dir<'a>, Measure<'a>)>,
    /// Children per row behind the platform.
    per_row: usize,
}

pub(super) struct Ctx<'a, E: ?Sized> {
    entries: &'a E,
    /// Files among the shown items (all of them, placed or not).
    root_files: usize,
    tree: Option<&'a Tree>,
    /// Scan node of each of the shown folder's subfolders (by name).
    tops: HashMap<&'a str, NodeId>,
    /// Now (for the patina).
    now: Timestamp,
}

/// The landscape of the shown items `entries`, with the subfolder scan `tree` where it is ready, aged as of
/// `now`.
pub(crate) fn build<E: RootEntries + ?Sized>(entries: &E, tree: Option<&Tree>, now: Timestamp) -> Scene {
    let ctx = Ctx::new(entries, tree, now);
    let root = Dir { owner: Owner::Root, source: DirSource::Shown };
    let m = ctx.measure(root);
    let mut scene = Scene::default();
    place(&mut scene, &ctx, root, &m, 0.0, 0.0);
    scene
}

fn place<E: RootEntries + ?Sized>(scene: &mut Scene, ctx: &Ctx<E>, dir: Dir, m: &Measure, cx: f32, near: f32) {
    let min = vec3(cx - m.w / 2.0, 0.0, near - m.d);
    let max = vec3(cx + m.w / 2.0, m.h, near);
    let platform = Aabb { min, max };
    let aged = patina(m.facts.modified, ctx.now);
    let (look, flags) = (Look::Platform { read: dir.source.is_read() }, ctx.flags(dir));
    let first = scene.add_block(Block { aabb: platform, owner: dir.owner, look, patina: aged, flags });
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
        scene.add_block(Block { aabb, owner, look: Look::File(class), patina: aged, flags });
        i += 1;
    });
    let more = ctx.more(dir);
    scene.add_group(Group { bounds, platform: first, end: scene.next_block(), more, size: m.facts.size });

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
            let way = scene.add_way(&way);
            members.push(Member { block: scene.next_block(), sign, way });
            (lo, hi) = (lo.min(child_cx), hi.max(child_cx));
            let before = scene.blocks().len();
            place(scene, ctx, *child, cm, child_cx, row_near);
            row_far = scene.blocks()[before..].iter().fold(row_far, |z, b| z.min(b.aabb.min.z));
            x += cm.sub_w + SIBLING_GAP;
        }
        lines.push([vec3(lo, LINK_Y, lane), vec3(hi, LINK_Y, lane)]);
        lanes = Some(lanes.map_or((lane, lane), |(first, _)| (first, lane)));
        far = row_far;
    }
    if let (Some(s), Some((first, last))) = (spine, lanes) {
        lines.push([vec3(s, LINK_Y, first), vec3(s, LINK_Y, last)]);
    }
    scene.add_road(first, lines.into_iter().map(|line| (line, false)), members);
}

impl<'a, E: RootEntries + ?Sized> Ctx<'a, E> {
    /// The shown items.
    pub(super) fn entries(&self) -> &'a E {
        self.entries
    }

    /// Now (for the patina).
    pub(super) fn now(&self) -> Timestamp {
        self.now
    }

    pub(super) fn new(entries: &'a E, tree: Option<&'a Tree>, now: Timestamp) -> Self {
        let tops = tree.map_or_else(HashMap::new, |t| t.tops().map(|n| (t.name(n), n)).collect());
        let root_files = entries.rows().filter(|&row| !entries.is_folder(row)).count();
        Ctx { entries, root_files, tree, tops, now }
    }

    /// Calls `f` with each file of `dir` placed on its platform: owner, size, last write time, class, flags.
    pub(super) fn files(&self, dir: Dir, mut f: impl FnMut(Owner, u64, Option<Timestamp>, FileClass, NodeFlags)) {
        match dir.source {
            DirSource::Shown => {
                let rows = self.entries.rows().filter(|&row| !self.entries.is_folder(row)).take(MAX_ROOT_FILES);
                for row in rows {
                    let e = self.entries.entry(row);
                    let EntryKind::File(size) = e.kind else { continue };
                    f(Owner::Row(row), size, e.modified, FileClass::of(Ext::of_name(e.name).as_ref()), e.flags);
                }
            }
            DirSource::Scanned { tree, node } => {
                for c in tree[node].contents().map(|n| n.files()).unwrap_or_default() {
                    let child = &tree[c];
                    if let NodeKind::File(class) = child.kind {
                        f(Owner::Node(c), child.size, child.modified, class, child.flags);
                    }
                }
            }
            DirSource::Unscanned => {}
        }
    }

    /// The flags of folder `dir`'s platform: the shown item's (hidden, link) and the scan's (no access, another
    /// file system).
    pub(super) fn flags(&self, dir: Dir) -> NodeFlags {
        let item = match dir.owner {
            Owner::Row(row) => self.entries.entry(row).flags,
            Owner::Root | Owner::Node(_) | Owner::Behind(_) => NodeFlags::NONE,
        };
        item.union(dir.source.node().map_or(NodeFlags::NONE, |n| n.flags))
    }

    /// The size and newest change of `dir` as far as known: the root sums its items (a folder by its calculated
    /// total, else by the scan), a subfolder takes its calculated total or the scan's sum.
    pub(super) fn facts(&self, dir: Dir) -> Facts {
        let scanned_size = |n: &Node| KnownSize::scanned(n.size, n.is_complete());
        match dir.owner {
            Owner::Root => {
                let mut facts = Facts { size: KnownSize::Exact(0), modified: None };
                for row in self.entries.rows() {
                    let e = self.entries.entry(row);
                    facts.modified = facts.modified.max(e.modified);
                    let node = self.top(e.name).read_node();
                    let size = match (e.kind.bytes(), node) {
                        (Some(bytes), _) => KnownSize::Exact(bytes),
                        (None, Some(n)) => {
                            facts.modified = facts.modified.max(n.modified);
                            scanned_size(n)
                        }
                        (None, None) => KnownSize::Unknown,
                    };
                    facts.size = facts.size.plus(size);
                }
                facts
            }
            Owner::Row(row) => {
                let e = self.entries.entry(row);
                let node = dir.source.read_node();
                let modified = e.modified.max(node.and_then(|n| n.modified));
                let size = match (e.kind.bytes(), node) {
                    (Some(bytes), _) => KnownSize::Exact(bytes),
                    (None, Some(n)) => scanned_size(n),
                    (None, None) => KnownSize::Unknown,
                };
                Facts { size, modified }
            }
            Owner::Node(_) => {
                let modified = dir.source.node().and_then(|n| n.modified);
                let size = dir.source.read_node().map_or(KnownSize::Unknown, scanned_size);
                Facts { size, modified }
            }
            Owner::Behind(_) => Facts::default(),
        }
    }

    /// Where the contents of the shown folder's subfolder named `name` come from.
    fn top(&self, name: &str) -> DirSource<'a> {
        DirSource::of_node(self.tree, self.tops.get(name).copied())
    }

    pub(super) fn file_count(&self, dir: Dir) -> usize {
        match dir.source {
            DirSource::Shown => self.root_files.min(MAX_ROOT_FILES),
            DirSource::Scanned { tree, node } => tree[node].contents().map_or(0, |c| c.files as usize),
            DirSource::Unscanned => 0,
        }
    }

    pub(super) fn more(&self, dir: Dir) -> u32 {
        match dir.source {
            DirSource::Shown => {
                let files = self.root_files;
                let dirs = self.entries.count() - files;
                (files.saturating_sub(MAX_ROOT_FILES) + dirs.saturating_sub(MAX_ROOT_DIRS)) as u32
            }
            DirSource::Scanned { tree, node } => {
                tree[node].contents().map_or(0, |c| c.entries.saturating_sub(c.files + c.dirs))
            }
            DirSource::Unscanned => 0,
        }
    }

    pub(super) fn subdirs(&self, dir: Dir<'a>) -> Vec<Dir<'a>> {
        match dir.source {
            DirSource::Shown => self
                .entries
                .rows()
                .filter(|&row| self.entries.is_folder(row))
                .take(MAX_ROOT_DIRS)
                .map(|row| Dir { owner: Owner::Row(row), source: self.top(self.entries.entry(row).name) })
                .collect(),
            DirSource::Scanned { tree, node } => {
                let folders = tree[node].contents().map(|c| c.folders()).unwrap_or_default();
                folders.map(|c| Dir { owner: Owner::Node(c), source: DirSource::Scanned { tree, node: c } }).collect()
            }
            DirSource::Unscanned => Vec::new(),
        }
    }

    fn measure(&self, dir: Dir<'a>) -> Measure<'a> {
        let n = self.file_count(dir);
        let cols = (n as f32).sqrt().ceil().max(1.0) as usize;
        let rows = n.div_ceil(cols).max(1);
        let w = (cols as f32 * CELL + 2.0 * MARGIN).max(MIN_PLATFORM);
        let d = (rows as f32 * CELL + 2.0 * MARGIN).max(MIN_PLATFORM);
        let children: Vec<(Dir<'a>, Measure<'a>)> =
            self.subdirs(dir).into_iter().map(|c| (c, self.measure(c))).collect();
        // Few children stand in one row (the classic look); many wrap into rows so the landscape stays compact.
        let per_row = ((children.len() * 2) as f32).sqrt().ceil().max(6.0) as usize;
        let rows_w = children
            .chunks(per_row)
            .map(|row| row.iter().map(|(_, c)| c.sub_w).sum::<f32>() + SIBLING_GAP * (row.len() - 1) as f32)
            .fold(0.0, f32::max);
        // Several rows keep room on both sides for the spine (both, so the folder stays centered over them).
        let spine = if children.len() > per_row { 2.0 * SPINE_GAP } else { 0.0 };
        let facts = self.facts(dir);
        let h = platform_height(facts.size.bytes());
        Measure { facts, h, w, d, cols, sub_w: w.max(rows_w + spine), rows_w, children, per_row }
    }
}
