//! The landscape's layout: the shown folder's platform with its files as blocks, its subfolders' platforms in rows
//! behind it, theirs behind them, measured first (every subtree's width) and then placed, all of it written into a
//! [`Scene`].

use super::math::{Aabb, vec3};
use super::scene::{
    BLOCK, Block, CELL, Group, LEVEL_GAP, LINK_Y, Look, MARGIN, MAX_ROOT_DIRS, MAX_ROOT_FILES, MIN_PLATFORM, Member,
    Owner, RootEntries, SIBLING_GAP, Scene, file_height, patina, platform_height,
};
use filemar_fs::listing::Ext;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::FileClass;
use filemar_fs::tree::{NodeKind, Tree};
use std::collections::HashMap;

/// Space between a folder's rows of subfolders and the spine left of them that joins the rows' lanes.
const SPINE_GAP: f32 = 1.5;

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
    pub(super) modified: Option<Timestamp>,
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
    entries: &'a E,
    /// Files among the shown items (all of them, placed or not).
    root_files: usize,
    tree: Option<&'a Tree>,
    /// Scan node of each of the shown folder's subfolders (by name).
    tops: HashMap<&'a str, u32>,
    /// Now (for the patina).
    now: Timestamp,
}

/// The landscape of the shown items `entries`, with the subfolder scan `tree` where it is ready, aged as of
/// `now`.
pub(crate) fn build<E: RootEntries + ?Sized>(entries: &E, tree: Option<&Tree>, now: Timestamp) -> Scene {
    let ctx = Ctx::new(entries, tree, now);
    let root = Dir { owner: Owner::Root, node: None };
    let m = ctx.measure(root);
    let mut scene = Scene::default();
    place(&mut scene, &ctx, root, &m, 0.0, 0.0);
    scene
}

fn place<E: RootEntries + ?Sized>(scene: &mut Scene, ctx: &Ctx<E>, dir: Dir, m: &Measure, cx: f32, near: f32) {
    let min = vec3(cx - m.w / 2.0, 0.0, near - m.d);
    let max = vec3(cx + m.w / 2.0, m.h, near);
    let read = dir.owner == Owner::Root
        || dir
            .node
            .is_some_and(|n| ctx.tree.is_some_and(|t| t.nodes()[n as usize].kind != NodeKind::Folder { read: false }));
    let first = scene.blocks().len() as u32;
    let platform = Aabb { min, max };
    let aged = patina(m.facts.modified, ctx.now);
    let (look, flags) = (Look::Platform { read }, ctx.flags(dir));
    scene.add_block(Block { aabb: platform, owner: dir.owner, look, patina: aged, flags });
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
    let (size, exact) = (m.facts.size, m.facts.exact);
    scene.add_group(Group { bounds, first, end: scene.blocks().len() as u32, more, size, exact });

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
            members.push(Member { block: scene.blocks().len() as u32, sign, way });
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

    /// The subfolder scan, where it is ready.
    pub(super) fn tree(&self) -> Option<&'a Tree> {
        self.tree
    }

    /// Now (for the patina).
    pub(super) fn now(&self) -> Timestamp {
        self.now
    }

    pub(super) fn new(entries: &'a E, tree: Option<&'a Tree>, now: Timestamp) -> Self {
        let tops = tree.map_or_else(HashMap::new, |t| (0..t.tops()).map(|n| (t.name(n), n)).collect());
        let root_files = (0..entries.count()).filter(|&row| !entries.is_folder(row)).count();
        Ctx { entries, root_files, tree, tops, now }
    }

    /// Calls `f` with each file of `dir` placed on its platform: owner, size, last write time, class, flags.
    pub(super) fn files(&self, dir: Dir, mut f: impl FnMut(Owner, u64, Option<Timestamp>, FileClass, u8)) {
        match (dir.owner, dir.node, self.tree) {
            (Owner::Root, _, _) => {
                let rows = (0..self.entries.count()).filter(|&row| !self.entries.is_folder(row)).take(MAX_ROOT_FILES);
                for row in rows {
                    let e = self.entries.entry(row);
                    f(
                        Owner::Row(row as u32),
                        e.size,
                        e.modified,
                        FileClass::of(Ext::of_name(e.name).as_ref()),
                        e.flags,
                    );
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
                let mut facts = Facts { size: Some(0), exact: true, modified: None };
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
                let modified = e.modified.max(node.and_then(|n| n.modified));
                match node {
                    _ if e.size > 0 => Facts { size: Some(e.size), exact: true, modified },
                    Some(n) => Facts { size: Some(n.size), exact: n.complete, modified },
                    None => Facts { size: None, exact: false, modified },
                }
            }
            Owner::Node(n) => {
                let modified = self.tree.and_then(|t| t.nodes()[n as usize].modified);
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
