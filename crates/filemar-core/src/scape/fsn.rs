//! The geometry of the FSN view (`ViewMode::Fsn`), after SGI's File System Navigator: every folder is a pedestal as
//! high as the size of its own files, its files stand on it as boxes as high as their size (painted in the color of
//! their age), and its subfolders stand in a row behind it, linked by wires fanning out from its back. Everything
//! the scan read is laid out at once. A folder with many children puts them in several rows behind it, reached by a
//! spine left of them, as many rows as make its subtree about [`ASPECT`] times as deep as wide: a subtree never runs
//! off sideways (neighbors stay close) nor endlessly towards the horizon. A pruned folder places none of its
//! subfolders and has a cut wire stub at its back instead. The result is an ordinary [`Scene`], so picking, flights,
//! roads and painting work as in the landscape.

use super::math::{Aabb, vec3};
use super::scan::Tree;
use super::scan::{Limits, NodeKind, flags};
use super::scene::{
    BLOCK, Block, CELL, Ctx, Dir, Group, LINK_Y, Link, Look, MARGIN, MIN_PLATFORM, Member, Owner, Road, RootEntries,
    Scene, Stub, file_height, patina,
};
use std::collections::HashSet;

/// The scan of the FSN view: the whole tree below the shown folder, nearest levels first, up to a node budget (the
/// original turned slow beyond about 1,500 folders; 8,000 nodes are about 2,000 folders and keep a large tree's
/// neighbors closer than more would); what lies beyond is not read, nor are links and other file systems.
pub const LIMITS: Limits = Limits {
    levels: u8::MAX,
    files_per_dir: 100,
    dirs_per_dir: 100,
    max_nodes: 8_000,
    show_hidden: false,
    mounted_tops: false,
};

/// Space between siblings, and the band between a pedestal and its row of children where the wires fan out.
const GAP: f32 = 2.0;
const LEVEL_GAP: f32 = 8.0;
/// How many times as deep as wide a subtree should be (the view looks into the depth, which it foreshortens).
const ASPECT: f32 = 2.0;
/// Space between a folder's rows of children and the spine left of them.
const SPINE_GAP: f32 = 1.5;
/// Pedestal height: of an unread folder, of an empty one, per decimal digit of its own files' bytes, and the most.
const UNREAD_HEIGHT: f32 = 0.2;
const MIN_HEIGHT: f32 = 0.3;
const HEIGHT_PER_DIGIT: f32 = 0.32;
const MAX_HEIGHT: f32 = 4.0;
/// Length of a pruned folder's cut wire stub.
const STUB: f32 = 1.6;

struct Measure {
    w: f32,
    d: f32,
    h: f32,
    cols: usize,
    /// Bytes of its own files (`None`: not read).
    own: Option<u64>,
    /// Width and depth of the subtree.
    sub_w: f32,
    sub_d: f32,
    children: Vec<(Dir, Measure)>,
    /// The rows of children: end index into `children` of each row, and each row's width.
    rows: Vec<(usize, f32)>,
    /// Pruned: it has subfolders, none of them placed.
    pruned: bool,
}

impl Scene {
    /// The FSN view of the shown items `entries` with the scan `tree`, aged as of `now` (seconds since the Unix
    /// epoch), without the subfolders of the folders in `pruned`.
    pub fn build_fsn<E: RootEntries + ?Sized>(
        entries: &E,
        tree: Option<&Tree>,
        now: i64,
        pruned: &HashSet<Owner>,
    ) -> Scene {
        let ctx = Ctx::new(entries, tree, now);
        let root = Dir { owner: Owner::Root, node: None };
        let m = measure(&ctx, root, pruned);
        let mut scene = Scene::default();
        scene.place_fsn(&ctx, root, &m, 0.0, 0.0);
        scene
    }

    fn place_fsn<E: RootEntries + ?Sized>(&mut self, ctx: &Ctx<E>, dir: Dir, m: &Measure, cx: f32, near: f32) {
        let back = near - m.d;
        let pedestal = Aabb { min: vec3(cx - m.w / 2.0, 0.0, back), max: vec3(cx + m.w / 2.0, m.h, near) };
        let first = self.blocks.len() as u32;
        let aged = patina(ctx.facts(dir).modified, ctx.now);
        let (read, flags) = (m.own.is_some(), ctx.flags(dir));
        let look = Look::Platform { read };
        self.blocks.push(Block { aabb: pedestal, owner: dir.owner, look, patina: aged, flags });
        let mut bounds = pedestal;
        let mut i = 0;
        // Rows from the back left, read like a page from the camera (the arrow keys move through them so).
        ctx.files(dir, |owner, size, modified, class, flags| {
            let (col, row) = (i % m.cols, i / m.cols);
            let x = pedestal.min.x + MARGIN + CELL * (col as f32 + 0.5);
            let z = back + MARGIN + CELL * (row as f32 + 0.5);
            let aabb = Aabb {
                min: vec3(x - BLOCK / 2.0, m.h, z - BLOCK / 2.0),
                max: vec3(x + BLOCK / 2.0, m.h + file_height(size), z + BLOCK / 2.0),
            };
            bounds = bounds.union(&aabb);
            let aged = patina(modified, ctx.now);
            self.blocks.push(Block { aabb, owner, look: Look::File(class), patina: aged, flags });
            i += 1;
        });
        let more = ctx.more(dir);
        self.groups.push(Group { bounds, first, end: self.blocks.len() as u32, more, size: m.own, exact: read });
        if m.pruned {
            let (a, b) = (vec3(cx, LINK_Y, back), vec3(cx, LINK_Y, back - STUB));
            self.stubs.push(Stub { platform: first, a, b });
        }
        if m.children.is_empty() {
            return;
        }
        let origin = vec3(cx, LINK_Y, back);
        let widest = m.rows.iter().map(|r| r.1).fold(0.0, f32::max);
        let spine = cx - widest / 2.0 - SPINE_GAP;
        let mut lines = Vec::with_capacity(m.children.len() + 2);
        let mut members = Vec::with_capacity(m.children.len());
        let (mut start, mut far) = (0, back);
        for (k, &(end, width)) in m.rows.iter().enumerate() {
            let row_near = far - LEVEL_GAP;
            // The first row's wires fan out from the pedestal's back, later rows' from the spine.
            let fan = if k == 0 { origin } else { vec3(spine, LINK_Y, far) };
            let mut x = cx - width / 2.0;
            let mut row_far = row_near;
            for (child, cm) in &m.children[start..end] {
                let child_cx = x + cm.sub_w / 2.0;
                let front = vec3(child_cx, LINK_Y, row_near);
                // The wire to a link or to another file system is dashed.
                lines.push(([fan, front], ctx.flags(*child) & (flags::LINK | flags::FOREIGN) != 0));
                let mut way = vec![origin];
                if k > 0 {
                    way.extend([vec3(spine, LINK_Y, back), fan]);
                }
                way.push(front);
                let way = self.add_way(&way);
                let sign = fan.lerp(front, 0.75);
                members.push(Member { block: self.blocks.len() as u32, sign, way });
                let before = self.blocks.len();
                self.place_fsn(ctx, *child, cm, child_cx, row_near);
                row_far = self.blocks[before..].iter().fold(row_far, |z, b| z.min(b.aabb.min.z));
                x += cm.sub_w + GAP;
            }
            (start, far) = (end, row_far);
            if k + 1 == m.rows.len() && k > 0 {
                // The spine: along the pedestal's back to the left, then back to the last row's band.
                lines.push(([origin, vec3(spine, LINK_Y, back)], false));
                lines.push(([vec3(spine, LINK_Y, back), fan], false));
            }
        }
        let road = self.roads.len() as u32;
        let links = (self.links.len() as u32, (self.links.len() + lines.len()) as u32);
        self.links.extend(lines.into_iter().map(|([a, b], dashed)| Link { a, b, road, dashed }));
        let member_range = (self.members.len() as u32, (self.members.len() + members.len()) as u32);
        self.members.extend(members);
        self.roads.push(Road { parent: first, links, members: member_range });
    }
}

fn measure<E: RootEntries + ?Sized>(ctx: &Ctx<E>, dir: Dir, pruned: &HashSet<Owner>) -> Measure {
    let root = dir.owner == Owner::Root;
    let n = ctx.file_count(dir);
    // The shown folder's field is square (the arrow keys know its columns); the others are deeper than wide, so
    // their subtrees stay narrow.
    let cols = if root { (n as f32).sqrt() } else { (n as f32 / 2.0).sqrt() }.ceil().max(1.0) as usize;
    let rows = n.div_ceil(cols).max(1);
    let w = (cols as f32 * CELL + 2.0 * MARGIN).max(MIN_PLATFORM);
    let d = (rows as f32 * CELL + 2.0 * MARGIN).max(MIN_PLATFORM);
    let own = own_size(ctx, dir);
    let h = own
        .map_or(UNREAD_HEIGHT, |b| (MIN_HEIGHT + (b as f64 + 1.0).log10() as f32 * HEIGHT_PER_DIGIT).min(MAX_HEIGHT));
    let subdirs = ctx.subdirs(dir);
    let cut = !subdirs.is_empty() && pruned.contains(&dir.owner);
    let mut m = Measure { w, d, h, cols, own, sub_w: w, sub_d: d, children: Vec::new(), rows: Vec::new(), pruned: cut };
    if subdirs.is_empty() || cut {
        return m;
    }
    let children: Vec<(Dir, Measure)> = subdirs.into_iter().map(|c| (c, measure(ctx, c, pruned))).collect();
    // Every number of rows is tried; the one whose subtree comes closest to the aspect wins (fewer rows on a tie).
    let total = children.iter().map(|(_, c)| c.sub_w).sum::<f32>() + GAP * (children.len() - 1) as f32;
    let (mut rows, mut best) = (Vec::new(), f32::INFINITY);
    let mut tried = Vec::new();
    for r in 1..=children.len() {
        let (width, depth) = arrange(&children, total / r as f32, &mut tried);
        // Several rows keep room on both sides for the spine (both, so the folder stays centered over them).
        let spine = if tried.len() > 1 { 2.0 * SPINE_GAP } else { 0.0 };
        let (sub_w, sub_d) = (w.max(width + spine), d + depth);
        let score = sub_w.max(sub_d / ASPECT);
        if score < best {
            (best, m.sub_w, m.sub_d) = (score, sub_w, sub_d);
            std::mem::swap(&mut rows, &mut tried);
        }
    }
    (m.children, m.rows) = (children, rows);
    m
}

/// Fills `rows` with `children` in rows of about `target` width (at least one child each): the end index and
/// width of each row; returns the widest row's width and the depth of all rows behind the pedestal.
fn arrange(children: &[(Dir, Measure)], target: f32, rows: &mut Vec<(usize, f32)>) -> (f32, f32) {
    rows.clear();
    let (mut width, mut row_d, mut depth) = (0.0f32, 0.0f32, 0.0f32);
    for (i, (_, c)) in children.iter().enumerate() {
        if i > 0 && width + GAP + c.sub_w > target {
            rows.push((i, width));
            depth += LEVEL_GAP + row_d;
            (width, row_d) = (c.sub_w, c.sub_d);
        } else {
            width = if i > 0 { width + GAP + c.sub_w } else { c.sub_w };
            row_d = row_d.max(c.sub_d);
        }
    }
    rows.push((children.len(), width));
    depth += LEVEL_GAP + row_d;
    (rows.iter().map(|r| r.1).fold(0.0, f32::max), depth)
}

/// Bytes of the own files of `dir` (`None`: not read).
fn own_size<E: RootEntries + ?Sized>(ctx: &Ctx<E>, dir: Dir) -> Option<u64> {
    if dir.owner == Owner::Root {
        let e = ctx.entries;
        return Some((0..e.count()).filter(|&r| !e.is_folder(r)).map(|r| e.entry(r).size).sum());
    }
    let node = &ctx.tree?.nodes[dir.node? as usize];
    (node.kind == NodeKind::Folder { read: true }).then_some(node.own)
}
