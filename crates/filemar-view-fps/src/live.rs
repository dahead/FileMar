//! The watcher's changes in the room (a new file grows out of the floor, a removed one fades where it stood, the
//! player stays where they are) and the entry counts of the room's folders, read one level deep on a worker for
//! their doors' labels and heights. Search results, server folders, archives and virtual folders are not counted:
//! their doors show no count and a middle height.

use super::level::{Level, class};
use super::render::{SpriteDraw, SpriteLook};
use crate::theme as tf;
use filemar_fs::listing::Applied;
use filemar_fs::listing::ItemIx;
use filemar_fs::tree::FileClass;
use filemar_view::file_age::FileAge;
use filemar_view::scan_job::{Feed, ScanJob};
use filemar_view::subfolder_counts::{CountRequest, Counted, SubfolderCounts};
use filemar_view::view_cx::{ViewMut, ViewRead};
use std::hash::{Hash, Hasher};

/// A removed file fading out where it stood.
#[derive(Clone, Copy)]
struct Ghost {
    x: f32,
    y: f32,
    z: f32,
    class: FileClass,
    scale: f32,
    start: f64,
}

/// The watcher's changes in the room and the folder's counts.
#[derive(Default)]
pub(crate) struct Watch {
    pub(crate) live: Live,
    pub(crate) counts: Counts,
}

#[derive(Default)]
pub(crate) struct Live {
    /// New files by a hash of their name, with the time they came.
    spawned: Vec<(u64, f64)>,
    ghosts: Vec<Ghost>,
}

/// What the counting worker sends back: the counts, and the list's load generation they were read for.
pub(crate) struct CountedFor {
    load: u64,
    counted: Counted,
}

/// The entry counts of the shown folder's subfolders: the scan for a load generation and what it read.
#[derive(Default)]
pub(crate) struct Counts {
    job: ScanJob<u64>,
    read: SubfolderCounts,
}

fn hash_name(name: &std::ffi::OsStr) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut h);
    h.finish()
}

impl Live {
    /// Watcher changes, before the view changes (the removed files still stand on their spots of `level`'s room,
    /// drawn as `sprites`).
    pub(crate) fn changes(
        &mut self,
        vcx: &mut ViewMut<'_>,
        applied: &Applied,
        cx: &gpui::App,
        level: &Level,
        sprites: &[SpriteDraw],
    ) {
        if vcx.core.mode() != crate::MODE || filemar_ui_base::anim::transitions_off(vcx.host().settings(cx)) {
            return;
        }
        let now = filemar_ui_base::anim::now();
        // The spots of a room built for other item indices stand for other files.
        let room_fits = level.built.is_some_and(|b| vcx.core.content().accepts(b.0.index));
        for &i in applied.removed.iter().filter(|_| room_fits) {
            let Some(s) = level.room.spot_of(i).map(|s| level.room.spots()[s]) else { continue };
            let class = class(&vcx.read(), i);
            let scale = sprites.iter().find(|d| d.item == Some(i)).map_or(tf::SPRITE_MIN, |d| d.scale);
            let z = level.room.ground(s.x, s.y);
            self.ghosts.push(Ghost { x: s.x, y: s.y, z, class, scale, start: now });
        }
        for &i in &applied.added {
            self.spawned.push((hash_name(vcx.core.listing().os_name(i)), now));
        }
    }

    /// How far a new file has grown (1: fully).
    pub(crate) fn spawn_scale(&self, vcx: &ViewRead<'_>, item: ItemIx, now: f64) -> f32 {
        if self.spawned.is_empty() {
            return 1.0;
        }
        let h = hash_name(vcx.core.listing().os_name(item));
        match self.spawned.iter().rev().find(|s| s.0 == h) {
            Some(&(_, t)) => {
                let k = ((now - t) as f32 / tf::SPAWN).clamp(0.0, 1.0);
                1.0 - (1.0 - k) * (1.0 - k)
            }
            None => 1.0,
        }
    }

    /// Adds the fading removed files to `sprites`; returns whether any still fades or grows.
    pub(crate) fn ghosts(&mut self, now: f64, sprites: &mut Vec<SpriteDraw>) -> bool {
        self.ghosts.retain(|g| ((now - g.start) as f32) < tf::FADE);
        self.spawned.retain(|s| ((now - s.1) as f32) < tf::SPAWN);
        for g in &self.ghosts {
            let k = ((now - g.start) as f32 / tf::FADE).clamp(0.0, 1.0);
            sprites.push(SpriteDraw {
                x: g.x,
                y: g.y,
                z: g.z,
                class: g.class,
                scale: g.scale,
                look: SpriteLook { age: FileAge::Old, ..SpriteLook::default() },
                alpha: 1.0 - k,
                item: None,
                depth: 0.0,
            });
        }
        !self.ghosts.is_empty() || !self.spawned.is_empty()
    }
}

impl Counts {
    /// The entry count of folder `item`, once read.
    pub(crate) fn count(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<u32> {
        self.read.count(vcx, item)
    }

    /// Whether the counts of the shown folder are still being read.
    pub(crate) fn counting(&self) -> bool {
        self.job.running()
    }

    /// The opening's height of folder `item`'s door: taller for more entries.
    pub(crate) fn door_height(&self, vcx: &ViewRead<'_>, item: ItemIx) -> f32 {
        match self.count(vcx, item) {
            Some(n) => {
                let t = ((n as f32 + 1.0).log10() / (tf::DOOR_FULL + 1.0).log10()).clamp(0.0, 1.0);
                tf::DOOR_MIN + (tf::DOOR_MAX - tf::DOOR_MIN) * t
            }
            None => (tf::DOOR_MIN + tf::DOOR_MAX) / 2.0,
        }
    }

    /// Starts reading the subfolders' entry counts when the shown folder is read.
    pub(crate) fn scan(&mut self, vcx: &mut ViewMut<'_>) {
        let generation = vcx.core.content().load_generation();
        if self.job.fits(generation) || vcx.is_loading() {
            return;
        }
        let mut job = std::mem::take(&mut self.job);
        job.restart();
        job.set_source(Some(generation));
        *self = Counts { job, ..Default::default() };
        if vcx.feed() == Feed::List {
            return;
        }
        let read = vcx.read();
        let Some(request) = CountRequest::of(&read, CountRequest::shown_folders(&read, tf::SCAN_FOLDERS)) else {
            return;
        };
        let (_, control) = self.job.start();
        let send = vcx.core.view_sender(super::ID);
        let started = filemar_ui_base::worker::spawn("fps-count", move || {
            if let Some(counted) = request.read(&control) {
                send.send(CountedFor { load: generation, counted });
            }
        });
        if !started {
            self.job.finish();
        }
    }

    /// Counts arrived from the worker (dropped when they are for another load).
    pub(crate) fn set(&mut self, vcx: &mut ViewMut<'_>, CountedFor { load, counted }: CountedFor) {
        if load != vcx.core.content().load_generation() {
            return;
        }
        self.job.finish();
        self.read = SubfolderCounts::from(counted);
    }
}
