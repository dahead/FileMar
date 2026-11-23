//! The watcher's changes in the level (a new file drops in from above at its sorted place, a removed one fades
//! where it stood, the character stays where it is) and what a worker finds out once per folder: the subfolders'
//! entry counts for their doors, which of them deny access (locked gates), which links are broken or lead back up
//! to a folder above (loop portals), and the next folder beside this one for the way on. Search results, server
//! folders, archives and virtual folders are not looked into.

use super::super::FileList;
use super::super::receive::Async;
use super::render::{ObjDraw, Pic};
use crate::theme::plat as tp;
use filemar_core::control::Control;
use filemar_core::listing::changes::Applied;
use filemar_core::plat::level::TILE_PX;
use filemar_core::scape::scan::{Limits, NodeKind, Tree, flags, scan};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Colors of the critters of the cleanup mode: an empty file, a broken link, a duplicate of a comparison.
const EMPTY_FILE: u32 = 0xFFD8DCE8;
const BROKEN_LINK: u32 = 0xFFA070E0;
const DUPLICATE: u32 = 0xFFF09040;

/// A removed file fading out where it stood.
#[derive(Clone, Copy)]
struct Ghost {
    draw: ObjDraw,
    start: f64,
}

#[derive(Default)]
pub(super) struct Live {
    /// New files by a hash of their name, with the time they came.
    spawned: Vec<(u64, f64)>,
    ghosts: Vec<Ghost>,
}

/// What the worker found out about the shown folder.
#[derive(Default)]
pub(in crate::list) struct Found {
    tree: Option<Arc<Tree>>,
    names: Vec<OsString>,
    broken: Vec<OsString>,
    loops: Vec<OsString>,
    next: Option<PathBuf>,
}

/// The worker's findings for the shown folder: the load generation they are for, the running worker, the findings
/// and the tree's node by folder name.
#[derive(Default)]
pub(super) struct Scan {
    generation: Option<u64>,
    job: Option<Control>,
    found: Found,
    nodes: HashMap<OsString, u32>,
    broken: HashSet<OsString>,
    loops: HashSet<OsString>,
}

impl FileList {
    /// Watcher changes, before the view changes (the removed files still stand in the level).
    pub(in crate::list) fn plat_changes(&mut self, applied: &Applied, cx: &gpui::App) {
        if !self.is_plat() || crate::anim::transitions_off(&crate::shared::Shared::get(cx).settings) {
            return;
        }
        let now = crate::anim::now();
        for &i in &applied.removed {
            let Some(o) = self.plat.level.objects.iter().find(|o| o.item == i).copied() else { continue };
            let t = TILE_PX as f32;
            let pic = self.plat_pic(i);
            let scale = match pic {
                Pic::File(_) | Pic::Critter(_) => super::render::object_scale(self.listing.item(i as usize).size),
                _ => 1.0,
            };
            let draw = ObjDraw { pic, x: o.x * t, y: o.y * t, scale, look: 0, alpha: 1.0, seed: i };
            self.plat.live.ghosts.push(Ghost { draw, start: now });
        }
        for &i in &applied.added {
            self.plat.live.spawned.push((super::hash_of(self.listing.os_name(i as usize)), now));
        }
    }

    /// How far above its place a new file still is (tiles) and how solid it is.
    pub(super) fn plat_drop_in(&self, item: u32, now: f64) -> (f32, f32) {
        if self.plat.live.spawned.is_empty() {
            return (0.0, 1.0);
        }
        let h = super::hash_of(self.listing.os_name(item as usize));
        match self.plat.live.spawned.iter().rev().find(|s| s.0 == h) {
            Some(&(_, t)) => {
                let k = ((now - t) as f32 / tp::DROP_IN).clamp(0.0, 1.0);
                ((1.0 - k) * (1.0 - k) * 5.0, (k * 2.0).min(1.0))
            }
            None => (0.0, 1.0),
        }
    }

    /// Adds the fading removed files to `draws`; returns whether any still fades or drops in.
    pub(super) fn plat_ghosts(&mut self, now: f64, draws: &mut Vec<ObjDraw>) -> bool {
        let live = &mut self.plat.live;
        live.ghosts.retain(|g| ((now - g.start) as f32) < tp::FADE);
        live.spawned.retain(|s| ((now - s.1) as f32) < tp::DROP_IN);
        for g in &live.ghosts {
            let k = ((now - g.start) as f32 / tp::FADE).clamp(0.0, 1.0);
            draws.push(ObjDraw { alpha: 1.0 - k, ..g.draw });
        }
        !live.ghosts.is_empty() || !live.spawned.is_empty()
    }

    /// What item `item` shows in the level.
    pub(super) fn plat_pic(&self, item: u32) -> Pic {
        let it = self.listing.item(item as usize);
        let name = self.listing.os_name(item as usize);
        let s = &self.plat.scan;
        if it.is_dir() {
            return match (it.is_link(), s.loops.contains(name)) {
                (true, true) => Pic::Loop,
                (true, false) => Pic::Portal,
                _ if self.plat_denied(item) => Pic::Gate,
                _ => Pic::Door,
            };
        }
        if self.plat.built.is_some_and(|b| b.4) {
            if it.is_link() && s.broken.contains(name) {
                return Pic::Critter(BROKEN_LINK);
            }
            if it.size == 0 && !it.is_link() {
                return Pic::Critter(EMPTY_FILE);
            }
            if self.plat.dupes.contains(&item) {
                return Pic::Critter(DUPLICATE);
            }
        }
        let class = filemar_core::scape::class::FileClass::of(self.listing.ext(item as usize));
        Pic::File(super::super::fps::art::class_index(class) as u8)
    }

    fn plat_node(&self, item: u32) -> Option<&filemar_core::scape::scan::Node> {
        let node = *self.plat.scan.nodes.get(self.listing.os_name(item as usize))?;
        self.plat.scan.found.tree.as_deref()?.nodes.get(node as usize)
    }

    /// Whether folder `item` denied reading it.
    fn plat_denied(&self, item: u32) -> bool {
        self.plat_node(item).is_some_and(|n| n.flags & flags::DENIED != 0)
    }

    /// The entry count of folder `item`, once read.
    pub(super) fn plat_count(&self, item: u32) -> Option<u32> {
        self.plat_node(item).filter(|n| n.kind == NodeKind::Folder { read: true }).map(|n| n.entries)
    }

    /// The newest change in folder `item`: of everything the worker read in it, else of the folder itself.
    pub(super) fn plat_newest(&self, item: u32) -> i64 {
        let own = self.listing.item(item as usize).modified;
        self.plat_node(item).map_or(own, |n| n.modified.max(own))
    }

    /// Whether the worker is still looking into the shown folder.
    pub(super) fn plat_counting(&self) -> bool {
        self.plat.scan.job.is_some()
    }

    /// The next folder beside the shown one (by name), once found.
    pub(super) fn plat_next_folder(&self) -> Option<PathBuf> {
        self.plat.scan.found.next.clone()
    }

    /// Starts the worker when the shown folder is read.
    pub(super) fn plat_scan(&mut self) {
        let generation = self.load_generation;
        if self.plat.scan.generation == Some(generation) || self.is_loading() {
            return;
        }
        if let Some(old) = self.plat.scan.job.take() {
            old.cancel();
        }
        self.plat.scan = Scan { generation: Some(generation), ..Default::default() };
        if self.search.is_some() || !self.has_local_items() || filemar_core::virtual_folder::is_virtual(&self.folder) {
            return;
        }
        let (mut tops, mut links) = (Vec::new(), Vec::new());
        for &i in &self.view {
            let it = self.listing.item(i as usize);
            let name = self.listing.os_name(i as usize).to_owned();
            if it.is_link() {
                links.push(name);
            } else if it.is_dir() && tops.len() < tp::SCAN_FOLDERS {
                tops.push(name);
            }
        }
        let control = Control::new();
        self.plat.scan.job = Some(control.clone());
        let limits = Limits {
            levels: 1,
            files_per_dir: 0,
            dirs_per_dir: 0,
            max_nodes: tops.len() as u32 + 1,
            show_hidden: self.show_hidden,
            mounted_tops: true,
        };
        let (send, reader, root, hidden) =
            (self.sender(), self.platform.dir_reader(), self.folder.clone(), self.show_hidden);
        let _ = std::thread::Builder::new().name("plat-scan".into()).spawn(move || {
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
                send(Async::Plat(generation, Box::new(found)));
            }
        });
    }

    /// The worker's findings arrived (dropped when they are for another load).
    pub(in crate::list) fn set_plat_found(&mut self, generation: u64, found: Found) {
        if generation != self.load_generation {
            return;
        }
        let s = &mut self.plat.scan;
        s.job = None;
        s.nodes = found.names.iter().enumerate().map(|(node, name)| (name.clone(), node as u32)).collect();
        s.broken = found.broken.iter().cloned().collect();
        s.loops = found.loops.iter().cloned().collect();
        s.found = found;
    }
}

/// The folder after `folder` among its parent's folders, by name (hidden ones only when shown).
fn next_beside(folder: &Path, reader: &dyn filemar_core::dir_reader::DirReader, hidden: bool) -> Option<PathBuf> {
    let (parent, own) = (folder.parent()?, folder.file_name()?.to_string_lossy().into_owned());
    let mut names = Vec::new();
    let _ = reader.read_dir(parent, &mut |name, meta| {
        let is_dir = meta.attrs & filemar_core::listing::ATTR_DIRECTORY != 0;
        let is_hidden = meta.attrs & filemar_core::listing::ATTR_HIDDEN != 0;
        if is_dir && (hidden || !is_hidden) {
            names.push(name.to_string_lossy().into_owned());
        }
    });
    names.sort_by(|a, b| filemar_core::listing::sort::natural_cmp(&a.to_lowercase(), &b.to_lowercase()));
    let lower = own.to_lowercase();
    let next = names.iter().find(|n| filemar_core::listing::sort::natural_cmp(&n.to_lowercase(), &lower).is_gt())?;
    Some(parent.join(next))
}
