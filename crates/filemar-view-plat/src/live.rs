//! The watcher's changes in the level (a new file drops in from above at its sorted place, a removed one fades
//! where it stood, the character stays where it is) and what a worker finds out once per folder: the subfolders'
//! entry counts for their doors, which of them deny access (locked gates), which links are broken or lead back up
//! to a folder above (loop portals), and the next folder beside this one for the way on. Search results, server
//! folders, archives and virtual folders are not looked into.

use super::Stage;
use super::render::{ObjDraw, Pic};
use crate::model::{Sign, Signer, TILE_PX};
use crate::theme as tp;
use filemar_fs::listing::Applied;
use filemar_fs::listing::ItemIx;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::{Limits, Node, NodeKind, Tree, scan};
use filemar_view::core::IndexStamp;
use filemar_view::core::ListCore;
use filemar_view::scan_job::ScanJob;
use filemar_view::view_cx::{ViewMut, ViewRead};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Colors of the critters of the cleanup mode: an empty file, a broken link, a duplicate of a comparison.
const EMPTY_FILE: u32 = 0xFFD8DCE8;
const BROKEN_LINK: u32 = 0xFFA070E0;
const DUPLICATE: u32 = 0xFFF09040;

/// A removed file fading out where it stood, and what its item index means.
#[derive(Clone, Copy)]
struct Ghost {
    draw: ObjDraw,
    start: f64,
    stamp: IndexStamp,
}

#[derive(Default)]
pub(super) struct Live {
    /// New files by a hash of their name, with the time they came.
    spawned: Vec<(u64, f64)>,
    ghosts: Vec<Ghost>,
}

/// What the worker found out about the shown folder.
#[derive(Default)]
pub(crate) struct Found {
    tree: Option<Arc<Tree>>,
    names: Vec<OsString>,
    broken: Vec<OsString>,
    loops: Vec<OsString>,
    next: Option<PathBuf>,
}

/// The worker's findings for the shown folder: the worker for a load generation, the findings and the tree's node by
/// folder name.
#[derive(Default)]
pub(super) struct Scan {
    job: ScanJob<u64>,
    found: Found,
    nodes: HashMap<OsString, u32>,
    broken: HashSet<OsString>,
    loops: HashSet<OsString>,
}

/// The folder's changes and its subfolder scan, and the sort groups of the whole folder (list position, group) for
/// the progress strip with what they are for.
#[derive(Default)]
pub(crate) struct FolderWatch {
    pub(crate) live: Live,
    scan: Scan,
    pub(crate) groups: Vec<(usize, Sign)>,
    groups_for: Option<(u64, u64, u64)>,
}

impl Stage<'_> {
    /// The removed files of a watcher change as they stand in the level (before the view changes), to fade out.
    pub(crate) fn removed_draws(&self, vcx: &ViewRead<'_>, applied: &Applied) -> Vec<ObjDraw> {
        let mut draws = Vec::new();
        for &i in &applied.removed {
            let level = self.course.level_items(vcx);
            let Some(o) = level.and_then(|l| l.objects.iter().find(|o| o.item == i)).copied() else { continue };
            let t = TILE_PX as f32;
            let pic = self.pic(vcx, i);
            draws.push(ObjDraw {
                item: i,
                pic,
                x: o.x * t,
                y: o.y * t,
                look: 0,
                alpha: 1.0,
                seed: i.as_u32(),
                ring: -1.0,
            });
        }
        draws
    }

    /// What item `item` shows in the level.
    pub(crate) fn pic(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Pic {
        let it = vcx.core.listing().item(item);
        let name = vcx.core.listing().os_name(item);
        let s = &self.watch.scan;
        if it.is_dir() {
            return match (it.is_link(), s.loops.contains(name)) {
                (true, true) => Pic::Loop,
                (true, false) => Pic::Portal,
                _ if self.watch.denied(vcx, item) => Pic::Gate,
                _ => Pic::Door,
            };
        }
        if self.course.built.is_some_and(|b| b.3) {
            if it.is_link() && s.broken.contains(name) {
                return Pic::Critter(BROKEN_LINK);
            }
            if it.size == 0 && !it.is_link() {
                return Pic::Critter(EMPTY_FILE);
            }
            if self.exhibits.stacks_now(vcx).is_some_and(|st| st.dupes.contains(&item)) {
                return Pic::Critter(DUPLICATE);
            }
        }
        let class = filemar_fs::tree::FileClass::of(vcx.core.listing().ext(item));
        Pic::File(filemar_view::art::class_index(class) as u8)
    }
}

impl FolderWatch {
    /// Watcher changes, before the view changes: the removed files fade out as `removed` (as they stood in the
    /// level), the added ones drop in.
    pub(crate) fn changes(&mut self, vcx: &ViewRead<'_>, applied: &Applied, removed: Vec<ObjDraw>) {
        let now = filemar_ui_base::anim::now();
        let stamp = vcx.core.content().index_stamp();
        self.live.ghosts.extend(removed.into_iter().map(|draw| Ghost { draw, start: now, stamp }));
        for &i in &applied.added {
            self.live.spawned.push((super::hash_of(vcx.core.listing().os_name(i)), now));
        }
    }

    /// The sort groups of the whole folder, for the progress strip (worked out again only when the view changed).
    pub(crate) fn groups(&mut self, vcx: &ViewRead<'_>) {
        let key = (vcx.core.content().load_generation(), vcx.core.shown().version(), vcx.core.content().version());
        if self.groups_for == Some(key) {
            return;
        }
        self.groups_for = Some(key);
        self.groups.clear();
        let signer = Signer::new(vcx.core.shown().sort().key);
        let mut last = None;
        for (pos, &i) in vcx.core.shown().view().iter().enumerate() {
            if vcx.core.listing().item(i).is_dir() {
                continue;
            }
            let s = signer.sign(vcx.core.listing(), i);
            if s != Sign::None && last != Some(s) {
                self.groups.push((pos, s));
            }
            last = Some(s);
        }
    }

    /// How far above its place a new file still is (tiles) and how solid it is.
    pub(crate) fn drop_in(&self, vcx: &ViewRead<'_>, item: ItemIx, now: f64) -> (f32, f32) {
        if self.live.spawned.is_empty() {
            return (0.0, 1.0);
        }
        let h = super::hash_of(vcx.core.listing().os_name(item));
        match self.live.spawned.iter().rev().find(|s| s.0 == h) {
            Some(&(_, t)) => {
                let k = ((now - t) as f32 / tp::DROP_IN).clamp(0.0, 1.0);
                ((1.0 - k) * (1.0 - k) * 5.0, (k * 2.0).min(1.0))
            }
            None => (0.0, 1.0),
        }
    }

    /// Adds the fading removed files to `draws`; returns whether any still fades or drops in.
    pub(crate) fn ghosts(&mut self, now: f64, core: &ListCore, draws: &mut Vec<ObjDraw>) -> bool {
        let live = &mut self.live;
        // A ghost of other items (a refresh came) would name whichever item now has its index. Ghosts are of removed
        // items, so the stamp alone decides (`resolve` would let every one go).
        let fits = |g: &Ghost| core.content().accepts(g.stamp) && core.listing().contains(g.draw.item);
        live.ghosts.retain(|g| ((now - g.start) as f32) < tp::FADE && fits(g));
        live.spawned.retain(|s| ((now - s.1) as f32) < tp::DROP_IN);
        for g in &live.ghosts {
            let k = ((now - g.start) as f32 / tp::FADE).clamp(0.0, 1.0);
            draws.push(ObjDraw { alpha: 1.0 - k, ..g.draw });
        }
        !live.ghosts.is_empty() || !live.spawned.is_empty()
    }

    fn node(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<&filemar_fs::tree::Node> {
        let node = *self.scan.nodes.get(vcx.core.listing().os_name(item))?;
        self.scan.found.tree.as_deref()?.nodes().get(node as usize)
    }

    /// Whether folder `item` denied reading it.
    fn denied(&self, vcx: &ViewRead<'_>, item: ItemIx) -> bool {
        self.node(vcx, item).is_some_and(|n| n.flags & Node::DENIED != 0)
    }

    /// The entry count of folder `item`, once read.
    pub(crate) fn count(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<u32> {
        self.node(vcx, item).filter(|n| n.kind == NodeKind::Folder { read: true }).map(|n| n.entries)
    }

    /// The newest change in folder `item`: of everything the worker read in it, else of the folder itself.
    pub(crate) fn newest(&self, vcx: &ViewRead<'_>, item: ItemIx) -> i64 {
        let own = vcx.core.listing().item(item).modified;
        self.node(vcx, item).map_or(own, |n| n.modified.max(own)).map_or(0, Timestamp::unix)
    }

    /// Whether the worker is still looking into the shown folder.
    pub(crate) fn counting(&self) -> bool {
        self.scan.job.running()
    }

    /// The next folder beside the shown one (by name), once found.
    pub(crate) fn next_folder(&self) -> Option<PathBuf> {
        self.scan.found.next.clone()
    }

    /// Starts the worker when the shown folder is read.
    pub(crate) fn scan(&mut self, vcx: &mut ViewMut<'_>) {
        let generation = vcx.core.content().load_generation();
        if self.scan.job.fits(generation) || vcx.is_loading() {
            return;
        }
        let mut job = std::mem::take(&mut self.scan.job);
        job.restart();
        job.set_source(Some(generation));
        self.scan = Scan { job, ..Default::default() };
        if vcx.in_search() || !vcx.core.place().kind().items_local() {
            return;
        }
        let (mut tops, mut links) = (Vec::new(), Vec::new());
        for &i in vcx.core.shown().view() {
            let it = vcx.core.listing().item(i);
            let name = vcx.core.listing().os_name(i).to_owned();
            if it.is_link() {
                links.push(name);
            } else if it.is_dir() && tops.len() < tp::SCAN_FOLDERS {
                tops.push(name);
            }
        }
        let (_, control) = self.scan.job.start();
        let limits = Limits {
            levels: 1,
            files_per_dir: 0,
            dirs_per_dir: 0,
            max_nodes: tops.len() as u32 + 1,
            show_hidden: vcx.core.shown().show_hidden(),
            mounted_tops: true,
        };
        let (send, reader, root, hidden) = (
            vcx.core.view_sender(super::ID),
            filemar_platform::current().dir_reader(),
            vcx.core.folder().to_path_buf(),
            vcx.core.shown().show_hidden(),
        );
        let started = filemar_ui_base::worker::spawn("plat-scan", move || {
            let mut found = Found::default();
            if !tops.is_empty() {
                let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control) else { return };
                found.tree = Some(Arc::new(tree));
            }
            found.names = tops;
            let here = std::fs::canonicalize(&root).ok();
            for name in links {
                if control.is_cancelled() {
                    return;
                }
                match std::fs::canonicalize(root.join(&name)) {
                    Err(_) => found.broken.push(name),
                    Ok(target) if here.as_ref().is_some_and(|h| h.starts_with(&target)) => found.loops.push(name),
                    Ok(_) => {}
                }
            }
            found.next = next_beside(&root, reader.as_ref(), hidden);
            if !control.is_cancelled() {
                send.send(generation, super::PlatMsg::Found(Box::new(found)));
            }
        });
        if !started {
            self.scan.job.finish();
        }
    }

    /// The worker's findings arrived (dropped when they are for another load).
    pub(crate) fn set_found(&mut self, vcx: &mut ViewMut<'_>, generation: u64, found: Found) {
        if generation != vcx.core.content().load_generation() {
            return;
        }
        let s = &mut self.scan;
        s.job.finish();
        s.nodes = found.names.iter().enumerate().map(|(node, name)| (name.clone(), node as u32)).collect();
        s.broken = found.broken.iter().cloned().collect();
        s.loops = found.loops.iter().cloned().collect();
        s.found = found;
    }
}

/// The folder after `folder` among its parent's folders, by name (hidden ones only when shown).
fn next_beside(folder: &Path, reader: &dyn filemar_fs::listing::DirReader, hidden: bool) -> Option<PathBuf> {
    let (parent, own) = (folder.parent()?, folder.file_name()?.to_string_lossy().into_owned());
    let mut names = Vec::new();
    let _ = reader.read_dir(parent, &mut |name, meta| {
        let is_dir = meta.attrs & filemar_fs::listing::ATTR_DIRECTORY != 0;
        let is_hidden = meta.attrs & filemar_fs::listing::ATTR_HIDDEN != 0;
        if is_dir && (hidden || !is_hidden) {
            names.push(name.to_string_lossy().into_owned());
        }
    });
    names.sort_by(|a, b| filemar_fs::listing::natural_cmp(&a.to_lowercase(), &b.to_lowercase()));
    let lower = own.to_lowercase();
    let next = names.iter().find(|n| filemar_fs::listing::natural_cmp(&n.to_lowercase(), &lower).is_gt())?;
    Some(parent.join(next))
}
