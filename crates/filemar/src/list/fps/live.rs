//! The watcher's changes in the room (a new file grows out of the floor, a removed one fades where it stood, the
//! player stays where they are) and the entry counts of the room's folders, read one level deep on a worker for
//! their doors' labels and heights. Search results, server folders, archives and virtual folders are not counted:
//! their doors show no count and a middle height.

use super::super::FileList;
use super::super::receive::Async;
use super::super::scan_job::ScanJob;
use super::render::SpriteDraw;
use crate::theme::fps as tf;
use filemar_core::listing::changes::Applied;
use filemar_core::scape::scan::{Limits, NodeKind, Tree, scan};
use std::collections::HashMap;
use std::ffi::OsString;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// A removed file fading out where it stood.
#[derive(Clone, Copy)]
struct Ghost {
    x: f32,
    y: f32,
    z: f32,
    art: u8,
    scale: f32,
    start: f64,
}

#[derive(Default)]
pub(super) struct Live {
    /// New files by a hash of their name, with the time they came.
    spawned: Vec<(u64, f64)>,
    ghosts: Vec<Ghost>,
}

/// The entry counts of the shown folder's subfolders: the scan for a load generation, the tree and its node by
/// folder name.
#[derive(Default)]
pub(super) struct Counts {
    job: ScanJob<u64>,
    tree: Option<Arc<Tree>>,
    nodes: HashMap<OsString, u32>,
}

fn hash_name(name: &std::ffi::OsStr) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut h);
    h.finish()
}

impl FileList {
    /// Watcher changes, before the view changes (the removed files still stand on their spots).
    pub(in crate::list) fn fps_changes(&mut self, applied: &Applied, cx: &gpui::App) {
        if !self.is_fps() || crate::anim::transitions_off(&crate::shared::Shared::get(cx).settings) {
            return;
        }
        let now = crate::anim::now();
        for &i in &applied.removed {
            let Some(s) = self.views.fps.room.spot_of(i).map(|s| self.views.fps.room.spots[s]) else { continue };
            let art = super::art::class_index(self.fps_class(i)) as u8;
            let scale = self.views.fps.sprites.iter().find(|d| d.item == i).map_or(tf::SPRITE_MIN, |d| d.scale);
            let z = self.views.fps.room.ground(s.x, s.y);
            self.views.fps.live.ghosts.push(Ghost { x: s.x, y: s.y, z, art, scale, start: now });
        }
        for &i in &applied.added {
            self.views.fps.live.spawned.push((hash_name(self.core.listing.os_name(i as usize)), now));
        }
    }

    /// How far a new file has grown (1: fully).
    pub(super) fn fps_spawn_scale(&self, item: u32, now: f64) -> f32 {
        if self.views.fps.live.spawned.is_empty() {
            return 1.0;
        }
        let h = hash_name(self.core.listing.os_name(item as usize));
        match self.views.fps.live.spawned.iter().rev().find(|s| s.0 == h) {
            Some(&(_, t)) => {
                let k = ((now - t) as f32 / tf::SPAWN).clamp(0.0, 1.0);
                1.0 - (1.0 - k) * (1.0 - k)
            }
            None => 1.0,
        }
    }

    /// Adds the fading removed files to `sprites`; returns whether any still fades or grows.
    pub(super) fn fps_ghosts(&mut self, now: f64, sprites: &mut Vec<SpriteDraw>) -> bool {
        let live = &mut self.views.fps.live;
        live.ghosts.retain(|g| ((now - g.start) as f32) < tf::FADE);
        live.spawned.retain(|s| ((now - s.1) as f32) < tf::SPAWN);
        for g in &live.ghosts {
            let k = ((now - g.start) as f32 / tf::FADE).clamp(0.0, 1.0);
            sprites.push(SpriteDraw {
                x: g.x,
                y: g.y,
                z: g.z,
                art: g.art,
                scale: g.scale,
                look: super::render::OLD,
                alpha: 1.0 - k,
                item: u32::MAX,
                depth: 0.0,
            });
        }
        !live.ghosts.is_empty() || !live.spawned.is_empty()
    }

    /// The entry count of folder `item`, once read.
    pub(super) fn fps_count(&self, item: u32) -> Option<u32> {
        let c = &self.views.fps.counts;
        let node = *c.nodes.get(self.core.listing.os_name(item as usize))?;
        let n = &c.tree.as_deref()?.nodes[node as usize];
        (n.kind == NodeKind::Folder { read: true }).then_some(n.entries)
    }

    /// Whether the counts of the shown folder are still being read.
    pub(super) fn fps_counting(&self) -> bool {
        self.views.fps.counts.job.running()
    }

    /// The opening's height of folder `item`'s door: taller for more entries.
    pub(super) fn fps_door_height(&self, item: u32) -> f32 {
        match self.fps_count(item) {
            Some(n) => {
                let t = ((n as f32 + 1.0).log10() / (tf::DOOR_FULL + 1.0).log10()).clamp(0.0, 1.0);
                tf::DOOR_MIN + (tf::DOOR_MAX - tf::DOOR_MIN) * t
            }
            None => (tf::DOOR_MIN + tf::DOOR_MAX) / 2.0,
        }
    }

    /// Starts reading the subfolders' entry counts when the shown folder is read.
    pub(super) fn fps_scan(&mut self) {
        let generation = self.core.load_generation;
        if self.views.fps.counts.job.fits(generation) || self.is_loading() {
            return;
        }
        let mut job = std::mem::take(&mut self.views.fps.counts.job);
        job.restart();
        job.set_source(Some(generation));
        self.views.fps.counts = Counts { job, ..Default::default() };
        if self.search.is_some() || !self.has_local_items() {
            return;
        }
        let tops: Vec<OsString> = self
            .core
            .view
            .iter()
            .filter(|&&i| self.core.listing.item(i as usize).is_dir())
            .take(tf::SCAN_FOLDERS)
            .map(|&i| self.core.listing.os_name(i as usize).to_owned())
            .collect();
        if tops.is_empty() {
            return;
        }
        let (_, control) = self.views.fps.counts.job.start();
        let limits = Limits {
            levels: 1,
            files_per_dir: 0,
            dirs_per_dir: 0,
            max_nodes: tops.len() as u32 + 1,
            show_hidden: self.core.show_hidden,
            mounted_tops: true,
        };
        let (send, reader, root) = (self.sender(), self.core.platform.dir_reader(), self.core.folder.clone());
        let _ = std::thread::Builder::new().name("fps-count".into()).spawn(move || {
            if let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control) {
                send(Async::Fps(generation, Arc::new(tree), tops));
            }
        });
    }

    /// Counts arrived from the worker (dropped when they are for another load).
    pub(in crate::list) fn set_fps_counts(&mut self, generation: u64, tree: Arc<Tree>, names: Vec<OsString>) {
        if generation != self.core.load_generation {
            return;
        }
        let c = &mut self.views.fps.counts;
        c.job.finish();
        c.nodes = names.into_iter().enumerate().map(|(node, name)| (name, node as u32)).collect();
        c.tree = Some(tree);
    }
}
