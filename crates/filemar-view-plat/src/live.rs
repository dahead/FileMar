//! The watcher's changes in the level (a new file drops in from above at its sorted place, a removed one fades
//! where it stood, the character stays where it is) and what a worker finds out once per folder: the subfolders'
//! entry counts for their doors, which of them deny access (locked gates), which links are broken or lead back up
//! to a folder above (loop portals), and the next folder beside this one for the way on. Search results, server
//! folders, archives and virtual folders are not looked into.

use super::Stage;
use super::render::{ObjDraw, ObjLook};
use crate::model::{Exhibit, FileProblem, HouseKind, Sign, Signer, TILE_PX};
use crate::theme as tp;
use filemar_fs::listing::Applied;
use filemar_fs::listing::{ItemIx, Row, Rows};
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::time::Timestamp;
use filemar_fs::tree::NodeFlag;
use filemar_view::core::IndexStamp;
use filemar_view::core::ListCore;
use filemar_view::scan_job::{Feed, ScanJob};
use filemar_view::subfolder_counts::{CountRequest, Counted, SubfolderCounts};
use filemar_view::view_cx::{ViewMut, ViewRead};
use std::collections::HashSet;
use std::ffi::OsString;

/// A removed file fading out where it stood, and what its item index means.
#[derive(Clone, Copy)]
struct Ghost {
    draw: ObjDraw,
    start: f64,
    stamp: IndexStamp,
}

/// A new file dropping in: the listing's key of its name (its item index may change while it drops) and when it
/// came.
struct Spawned {
    name: u64,
    since: f64,
}

/// How a new file drops in this frame: how far above its place it still is (tiles) and how solid it is.
#[derive(Clone, Copy)]
pub(crate) struct DropIn {
    pub(crate) above: f32,
    pub(crate) alpha: f32,
}

impl DropIn {
    /// A file standing in its place.
    pub(crate) const LANDED: DropIn = DropIn { above: 0.0, alpha: 1.0 };
}

#[derive(Default)]
pub(super) struct Live {
    spawned: Vec<Spawned>,
    ghosts: Vec<Ghost>,
}

/// What the worker found out about the shown folder.
#[derive(Default)]
pub(crate) struct Found {
    counted: Option<Counted>,
    broken: Vec<OsString>,
    loops: Vec<OsString>,
    next: Option<LocalPath>,
}

/// The worker's findings for the shown folder: the worker for a load generation, the findings and the subfolders'
/// entry counts.
#[derive(Default)]
pub(super) struct Scan {
    job: ScanJob<u64>,
    found: Found,
    counts: SubfolderCounts,
    broken: HashSet<OsString>,
    loops: HashSet<OsString>,
}

/// Where a sort group of the whole folder starts: the list row of its first file.
#[derive(Clone, Copy)]
pub(crate) struct SignGroup {
    pub(crate) pos: Row,
    pub(crate) sign: Sign,
}

/// What the sort groups were worked out for: the load, the shown items' version and the content's.
#[derive(Clone, Copy, PartialEq)]
struct GroupsFor {
    load: u64,
    shown: u64,
    content: u64,
}

/// The folder's changes and its subfolder scan, and the sort groups of the whole folder for the progress strip
/// with what they are for.
#[derive(Default)]
pub(crate) struct FolderWatch {
    pub(crate) live: Live,
    scan: Scan,
    pub(crate) groups: Vec<SignGroup>,
    groups_for: Option<GroupsFor>,
}

impl Stage<'_> {
    /// The removed files of a watcher change as they stand in the level (before the view changes), to fade out.
    pub(crate) fn removed_draws(&self, vcx: &ViewRead<'_>, applied: &Applied) -> Vec<ObjDraw> {
        let mut draws = Vec::new();
        for &i in &applied.removed {
            let level = self.course.level_items(vcx);
            let Some(o) = level.and_then(|l| l.objects.iter().find(|o| o.item == i)).copied() else { continue };
            let t = TILE_PX as f32;
            draws.push(ObjDraw {
                item: i,
                exhibit: self.exhibit(vcx, i),
                x: o.x * t,
                y: o.y * t,
                look: ObjLook::PLAIN,
                alpha: 1.0,
                seed: i.as_u32(),
                rung: None,
            });
        }
        draws
    }

    /// What item `item` shows in the level.
    pub(crate) fn exhibit(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Exhibit {
        let it = vcx.core.listing().item(item);
        if it.is_dir() {
            return Exhibit::House(self.house_kind(vcx, item));
        }
        if self.course.cleanup() {
            let name = vcx.core.listing().os_name(item);
            if it.is_link() && self.watch.scan.broken.contains(name) {
                return Exhibit::Problem(FileProblem::BrokenLink);
            }
            if it.size == 0 && !it.is_link() {
                return Exhibit::Problem(FileProblem::EmptyFile);
            }
            if self.exhibits.stacks_now(vcx).is_some_and(|st| st.dupes.contains(&item)) {
                return Exhibit::Problem(FileProblem::Duplicate);
            }
        }
        Exhibit::File(filemar_fs::tree::FileClass::of(vcx.core.listing().ext(item)))
    }

    /// The door of the house of folder `item`.
    pub(crate) fn house_kind(&self, vcx: &ViewRead<'_>, item: ItemIx) -> HouseKind {
        let it = vcx.core.listing().item(item);
        let loops = || self.watch.scan.loops.contains(vcx.core.listing().os_name(item));
        if it.is_link() {
            if loops() { HouseKind::Loop } else { HouseKind::Portal }
        } else if self.watch.denied(vcx, item) {
            HouseKind::Gate
        } else {
            HouseKind::Door
        }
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
            self.live.spawned.push(Spawned { name: vcx.core.content().name_key(i), since: now });
        }
    }

    /// The sort groups of the whole folder, for the progress strip (worked out again only when the view changed).
    pub(crate) fn groups(&mut self, vcx: &ViewRead<'_>) {
        let key = GroupsFor {
            load: vcx.core.content().load_generation(),
            shown: vcx.core.shown().version(),
            content: vcx.core.content().version(),
        };
        if self.groups_for == Some(key) {
            return;
        }
        self.groups_for = Some(key);
        self.groups.clear();
        let signer = Signer::new(vcx.core.shown().sort().key);
        let mut last = None;
        let view = vcx.core.shown().view();
        for pos in Rows::all(view.len()) {
            let i = view[pos];
            if vcx.core.listing().item(i).is_dir() {
                continue;
            }
            let sign = signer.sign(vcx.core.listing(), i);
            if sign != Sign::None && last != Some(sign) {
                self.groups.push(SignGroup { pos, sign });
            }
            last = Some(sign);
        }
    }

    /// How item `item` drops in at `now`, if it is a new file.
    pub(crate) fn drop_in(&self, vcx: &ViewRead<'_>, item: ItemIx, now: f64) -> DropIn {
        if self.live.spawned.is_empty() {
            return DropIn::LANDED;
        }
        let name = vcx.core.content().name_key(item);
        match self.live.spawned.iter().rev().find(|s| s.name == name) {
            Some(s) => {
                let k = ((now - s.since) as f32 / tp::DROP_IN).clamp(0.0, 1.0);
                DropIn { above: (1.0 - k) * (1.0 - k) * 5.0, alpha: (k * 2.0).min(1.0) }
            }
            None => DropIn::LANDED,
        }
    }

    /// Adds the fading removed files to `draws`; returns whether any still fades or drops in.
    pub(crate) fn ghosts(&mut self, now: f64, core: &ListCore, draws: &mut Vec<ObjDraw>) -> bool {
        let live = &mut self.live;
        // A ghost of other items (a refresh came) would name whichever item now has its index. Ghosts are of removed
        // items, so the stamp alone decides (`resolve` would let every one go).
        let fits = |g: &Ghost| core.content().accepts(g.stamp) && core.listing().contains(g.draw.item);
        live.ghosts.retain(|g| ((now - g.start) as f32) < tp::FADE && fits(g));
        live.spawned.retain(|s| ((now - s.since) as f32) < tp::DROP_IN);
        for g in &live.ghosts {
            let k = ((now - g.start) as f32 / tp::FADE).clamp(0.0, 1.0);
            draws.push(ObjDraw { alpha: 1.0 - k, ..g.draw });
        }
        !live.ghosts.is_empty() || !live.spawned.is_empty()
    }

    fn node(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<&filemar_fs::tree::Node> {
        self.scan.counts.node(vcx, item)
    }

    /// Whether folder `item` denied reading it.
    fn denied(&self, vcx: &ViewRead<'_>, item: ItemIx) -> bool {
        self.node(vcx, item).is_some_and(|n| n.flags.has(NodeFlag::Denied))
    }

    /// The entry count of folder `item`, once read.
    pub(crate) fn count(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<u32> {
        self.node(vcx, item).and_then(|n| n.contents()).map(|c| c.entries)
    }

    /// The newest change in folder `item`: of everything the worker read in it, else of the folder itself.
    pub(crate) fn newest(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Timestamp> {
        let own = vcx.core.listing().item(item).modified;
        self.node(vcx, item).map_or(own, |n| n.modified.max(own))
    }

    /// Whether the worker is still looking into the shown folder.
    pub(crate) fn counting(&self) -> bool {
        self.scan.job.running()
    }

    /// The next folder beside the shown one (by name), once found.
    pub(crate) fn next_folder(&self) -> Option<Place> {
        self.scan.found.next.clone().map(Place::Folder)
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
        if vcx.feed() == Feed::List {
            return;
        }
        let (mut tops, mut links) = (Vec::new(), Vec::new());
        for &i in vcx.core.shown().view() {
            let it = vcx.core.listing().item(i);
            if it.is_link() {
                links.push(vcx.core.listing().os_name(i).to_owned());
            } else if it.is_dir() && tops.len() < tp::SCAN_FOLDERS {
                tops.push(i);
            }
        }
        let Some(root) = vcx.core.local_folder().cloned() else { return };
        let request = CountRequest::of(&vcx.read(), tops);
        let (_, control) = self.scan.job.start();
        let (send, reader, hidden) =
            (vcx.core.view_sender(super::ID), filemar_platform::current().dir_reader(), vcx.core.shown().show_hidden());
        let started = filemar_ui_base::worker::spawn("plat-scan", move || {
            let mut found = Found::default();
            if let Some(request) = request {
                let Some(counted) = request.read(&control) else { return };
                found.counted = Some(counted);
            }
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
                send.send(super::PlatMsg::Found { load: generation, found: Box::new(found) });
            }
        });
        if !started {
            self.scan.job.finish();
        }
    }

    /// The worker's findings arrived (dropped when they are for another load).
    pub(crate) fn set_found(&mut self, vcx: &mut ViewMut<'_>, load: u64, mut found: Found) {
        if load != vcx.core.content().load_generation() {
            return;
        }
        let s = &mut self.scan;
        s.job.finish();
        s.counts = found.counted.take().map(SubfolderCounts::from).unwrap_or_default();
        s.broken = found.broken.iter().cloned().collect();
        s.loops = found.loops.iter().cloned().collect();
        s.found = found;
    }
}

/// The folder after `folder` among its parent's folders, by name (hidden ones only when shown).
fn next_beside(folder: &LocalPath, reader: &dyn filemar_fs::listing::DirReader, hidden: bool) -> Option<LocalPath> {
    let (parent, own) = (folder.folder()?, folder.file_name()?.to_string_lossy().into_owned());
    let mut names = Vec::new();
    let _ = reader.read_dir(&parent, &mut |name, meta| {
        let is_hidden = meta.attrs.has(filemar_fs::listing::Attr::Hidden);
        if meta.kind.is_folder() && (hidden || !is_hidden) {
            names.push(name.to_string_lossy().into_owned());
        }
    });
    names.sort_by(|a, b| filemar_fs::listing::natural_cmp(&a.to_lowercase(), &b.to_lowercase()));
    let lower = own.to_lowercase();
    let next = names.iter().find(|n| filemar_fs::listing::natural_cmp(&n.to_lowercase(), &lower).is_gt())?;
    Some(parent.join(next))
}
