//! The landscape's hinterland: behind the camera's overview pose stands the shown folder's parent as a platform
//! with its own files, and the shown folder's siblings stand left and right of the shown folder's landscape, all
//! linked by one road like any folder to its subfolders. Turning around shows where one came from. The parent is
//! read once on a worker ([`read`]); the siblings are not read (their platforms are the thin unread ones).

use super::math::{Aabb, vec3};
use super::scene::KnownSize;
use super::scene::{
    BLOCK, Block, CELL, Group, LINK_Y, Look, MARGIN, MIN_PLATFORM, Member, Owner, SIBLING_GAP, Scene, file_height,
    patina, platform_height,
};
use super::view;
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::Attr;
use filemar_fs::listing::DirReader;
use filemar_fs::listing::Ext;
use filemar_fs::listing::natural_cmp;
use filemar_fs::path::LocalPath;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::{FileClass, NodeFlags};
use std::cmp::Ordering;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Siblings shown on each side of the shown folder at most (the nearest by name).
pub(crate) const MAX_SIBLINGS: usize = 24;
/// The parent's files placed at most (the largest).
pub(crate) const MAX_FILES: usize = 256;
/// Space between the overview pose and the parent's platform behind it.
const BEHIND_GAP: f32 = 8.0;
/// The parent's platform is at least this far in front of the shown folder's.
const MIN_BEHIND: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BehindKind {
    Parent,
    Folder,
    File(FileClass),
}

#[derive(Clone, Debug)]
pub(super) struct BehindEntry {
    pub name: String,
    pub os_name: OsString,
    pub kind: BehindKind,
    pub size: u64,
    pub modified: Option<Timestamp>,
}

/// The parent folder: entry 0 is the parent itself, then the siblings before the shown folder (nearest last), the
/// siblings after it (nearest first) and the parent's files (largest first).
#[derive(Clone, Debug, Default)]
pub(crate) struct Hinterland {
    parent: PathBuf,
    entries: Vec<BehindEntry>,
    before: usize,
    after: usize,
    /// Entries of the parent not shown (limits, hidden items).
    more: u32,
    /// Bytes of all the parent's own files (also those not placed).
    files_size: u64,
}

impl Hinterland {
    /// The parent folder.
    pub(crate) fn parent(&self) -> &Path {
        &self.parent
    }

    /// Bytes of entry `i`.
    pub(crate) fn size(&self, i: u32) -> u64 {
        self.entries[i as usize].size
    }

    pub(crate) fn name(&self, i: u32) -> &str {
        &self.entries[i as usize].name
    }

    pub(crate) fn kind(&self, i: u32) -> BehindKind {
        self.entries[i as usize].kind
    }

    pub(crate) fn path(&self, i: u32) -> PathBuf {
        match i {
            0 => self.parent.clone(),
            _ => self.parent.join(&self.entries[i as usize].os_name),
        }
    }

    /// The sibling folder named `name`.
    pub(crate) fn sibling(&self, name: &std::ffi::OsStr) -> Option<u32> {
        let siblings = 1..1 + self.before + self.after;
        siblings.map(|i| i as u32).find(|&i| self.entries[i as usize].os_name == name)
    }

    /// Places this hinterland in `scene` (aged as of `now`): the parent's platform centered behind the overview
    /// pose, the siblings in the shown folder's row beyond both sides of everything placed so far.
    pub(crate) fn place(&self, scene: &mut Scene, now: Timestamp) {
        let Some(root) = scene.blocks().first().copied() else { return };
        let (x0, x1) = scene
            .blocks()
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), b| (lo.min(b.aabb.min.x), hi.max(b.aabb.max.x)));
        let files = self.entries.len() - 1 - self.before - self.after;
        let cols = (files as f32).sqrt().ceil().max(1.0) as usize;
        let rows = files.div_ceil(cols).max(1);
        let (w, d) = (
            (cols as f32 * CELL + 2.0 * MARGIN).max(MIN_PLATFORM),
            (rows as f32 * CELL + 2.0 * MARGIN).max(MIN_PLATFORM),
        );
        let front = root.aabb.max.z;
        let back = (view::overview(scene).pos.z + BEHIND_GAP).max(front + MIN_BEHIND);
        let cx = (root.aabb.min.x + root.aabb.max.x) * 0.5;
        let ph = platform_height(Some(self.files_size));
        let parent = scene.blocks().len() as u32;
        let platform = Aabb { min: vec3(cx - w / 2.0, 0.0, back), max: vec3(cx + w / 2.0, ph, back + d) };
        let aged = |i: usize| patina(self.entries[i].modified, now);
        scene.add_block(Block {
            aabb: platform,
            owner: Owner::Behind(0),
            look: Look::Platform { read: true },
            patina: aged(0),
            flags: NodeFlags::NONE,
        });
        let mut bounds = platform;
        let first_file = 1 + self.before + self.after;
        for (k, i) in (first_file..self.entries.len()).enumerate() {
            let BehindKind::File(class) = self.entries[i].kind else { continue };
            let (col, row) = (k % cols, k / cols);
            let x = platform.min.x + MARGIN + CELL * (col as f32 + 0.5);
            let z = platform.min.z + MARGIN + CELL * (row as f32 + 0.5);
            let top = ph + file_height(self.entries[i].size);
            let aabb = Aabb {
                min: vec3(x - BLOCK / 2.0, ph, z - BLOCK / 2.0),
                max: vec3(x + BLOCK / 2.0, top, z + BLOCK / 2.0),
            };
            bounds = bounds.union(&aabb);
            let (owner, look) = (Owner::Behind(i as u32), Look::File(class));
            scene.add_block(Block { aabb, owner, look, patina: aged(i), flags: NodeFlags::NONE });
        }
        let more = self.more;
        let size = KnownSize::AtLeast(self.files_size);
        scene.add_group(Group { bounds, first: parent, end: scene.blocks().len() as u32, more, size });

        // The siblings before the shown folder stand left of everything (the nearest closest), those after it right.
        let lane = (front + back) * 0.5;
        let sign_z = (lane + front) * 0.5;
        let (start, lane_at) = (vec3(cx, LINK_Y, back), |x: f32| vec3(x, LINK_Y, lane));
        let way = |scene: &mut Scene, x: f32| scene.add_way(&[start, lane_at(cx), lane_at(x), vec3(x, LINK_Y, front)]);
        let way0 = way(scene, cx);
        let mut members = vec![Member { block: 0, sign: vec3(cx, LINK_Y, sign_z), way: way0 }];
        let (mut lo, mut hi) = (cx.min(x0), cx.max(x1));
        let step = MIN_PLATFORM + SIBLING_GAP;
        let left = (1..1 + self.before)
            .rev()
            .enumerate()
            .map(|(k, i)| (i, x0 - SIBLING_GAP - step * k as f32 - MIN_PLATFORM / 2.0));
        let right = (1 + self.before..first_file)
            .enumerate()
            .map(|(k, i)| (i, x1 + SIBLING_GAP + step * k as f32 + MIN_PLATFORM / 2.0));
        let sibling_h = platform_height(None);
        for (i, x) in left.chain(right) {
            let aabb = Aabb {
                min: vec3(x - MIN_PLATFORM / 2.0, 0.0, front - MIN_PLATFORM),
                max: vec3(x + MIN_PLATFORM / 2.0, sibling_h, front),
            };
            let b = scene.blocks().len() as u32;
            let look = Look::Platform { read: false };
            scene.add_block(Block {
                aabb,
                owner: Owner::Behind(i as u32),
                look,
                patina: aged(i),
                flags: NodeFlags::NONE,
            });
            scene.add_group(Group { bounds: aabb, first: b, end: b + 1, more: 0, size: KnownSize::Unknown });
            let way = way(scene, x);
            members.push(Member { block: b, sign: vec3(x, LINK_Y, sign_z), way });
            (lo, hi) = (lo.min(x), hi.max(x));
        }
        let mut lines = vec![[vec3(cx, LINK_Y, back), vec3(cx, LINK_Y, lane)]];
        lines.extend(members.iter().map(|m| [vec3(m.sign.x, LINK_Y, lane), vec3(m.sign.x, LINK_Y, front)]));
        lines.push([vec3(lo, LINK_Y, lane), vec3(hi, LINK_Y, lane)]);
        scene.add_road(parent, lines.into_iter().map(|line| (line, false)), members);
    }
}

/// Reads the parent of `folder` (`None`: it has none, or it cannot be read).
pub(crate) fn read(
    folder: &LocalPath,
    reader: &dyn DirReader,
    show_hidden: bool,
    control: &Control,
) -> Result<Option<Hinterland>, Cancelled> {
    let (Some(parent), Some(shown)) = (folder.folder(), folder.file_name()) else { return Ok(None) };
    if parent.as_os_str().is_empty() {
        return Ok(None);
    }
    control.checkpoint()?;
    let shown = shown.to_string_lossy();
    let (mut dirs, mut files, mut hidden) = (Vec::new(), Vec::new(), 0u32);
    let read = reader.read_dir(&parent, &mut |name, meta| {
        if !show_hidden && meta.attrs.has(Attr::Hidden) {
            hidden += 1;
            return;
        }
        let folder = meta.kind.is_folder();
        let lossy = name.to_string_lossy().into_owned();
        let kind =
            if folder { BehindKind::Folder } else { BehindKind::File(FileClass::of(Ext::of_name(&lossy).as_ref())) };
        let e = BehindEntry { name: lossy, os_name: name.to_owned(), kind, size: meta.size, modified: meta.modified };
        if folder { dirs.push(e) } else { files.push(e) }
    });
    if read.is_err() {
        return Ok(None);
    }
    control.checkpoint()?;
    dirs.retain(|e| e.name != shown);
    dirs.sort_unstable_by(|a, b| natural_cmp(&a.name, &b.name));
    let split = dirs.partition_point(|e| natural_cmp(&e.name, &shown) == Ordering::Less);
    let mut after: Vec<BehindEntry> = dirs.drain(split..).collect();
    let after_left = after.len().saturating_sub(MAX_SIBLINGS);
    after.truncate(MAX_SIBLINGS);
    let before: Vec<BehindEntry> = dirs.drain(split.saturating_sub(MAX_SIBLINGS)..).collect();
    let (left_out, total_files) = (dirs.len() + after_left, files.len());
    let files_size = files.iter().map(|e| e.size).sum();
    files.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| natural_cmp(&a.name, &b.name)));
    files.truncate(MAX_FILES);
    let newest = before.iter().chain(&after).chain(&files).filter_map(|e| e.modified).max();
    let name = parent.file_name().map_or_else(|| parent.to_string_lossy(), |n| n.to_string_lossy()).into_owned();
    let me = BehindEntry { name, os_name: OsString::new(), kind: BehindKind::Parent, size: 0, modified: newest };
    let more = (left_out + total_files - files.len()) as u32 + hidden;
    let (b, a) = (before.len(), after.len());
    let mut entries = Vec::with_capacity(1 + b + a + files.len());
    entries.push(me);
    entries.extend(before);
    entries.extend(after);
    entries.extend(files);
    Ok(Some(Hinterland { parent: parent.to_path_buf(), entries, before: b, after: a, more, files_size }))
}
