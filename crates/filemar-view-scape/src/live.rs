//! The watcher's changes in the landscape: a new block grows out of its platform, a deleted one sinks into it, and
//! one moved into a folder whose platform is in the scene glides along the roads into it when both are in view (the
//! folder a drop went to shortly before, else the one folder the same batch of changes touched). A rename (gone
//! and new with the same time, size and kind) does neither. An operation that changed a folder below the shown one
//! scans the subfolders again, so a drop into a scanned subfolder shows up there, growing too. None of it runs
//! with reduced motion, and nothing is drawn once it is over. Sinking and gliding blocks join the frame's painting
//! order as entries of their own ([`PaintEntry`]), so nearer blocks still cover them.

use super::sight::{Descent, Sight};
use super::{SceneKey, Stage, is_landscape};
use crate::model;
use crate::model::{Aabb, Vec3, along, vec3};
use crate::model::{Behind, Block, BlockId, Seen};
use crate::model::{Look, Owner};
use crate::model::{Projector, Scene};
use crate::theme as sm;
use filemar_fs::listing::Applied;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::ItemPath;
use filemar_fs::tree::{NodeId, Tree};
use filemar_ui_base::geom::Rect;
use filemar_view::core::ItemRef;
use filemar_view::item_fingerprint::{Arrivals, ItemFingerprint};
use filemar_view::view_cx::ViewRead;
use std::path::PathBuf;

/// What a frame paints in its order from far to near: a block of the scene, or one on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PaintEntry {
    Block(BlockId),
    Moving(MovingIx),
}

/// A block on its way, among the sinking or the gliding ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MovingIx {
    Sink(usize),
    Glide(usize),
}

/// Something and the time (animation clock) it started at.
#[derive(Clone, Copy)]
struct Since<T> {
    what: T,
    start: f64,
}

impl<T> Since<T> {
    fn now(what: T) -> Since<T> {
        Since { what, start: filemar_ui_base::anim::now() }
    }

    /// Seconds since it started, as of `now`.
    fn age(&self, now: f64) -> f32 {
        (now - self.start) as f32
    }

    /// How far it is through `duration` seconds as of `now` (0…1).
    fn progress(&self, now: f64, duration: f32) -> f32 {
        (self.age(now) / duration).clamp(0.0, 1.0)
    }
}

/// Something that grows: a list item, or a scan node of one scan version.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Grown {
    Item(ItemRef),
    Node { node: NodeId, tree: u64 },
}

/// A block that left the scene, as it stood there.
#[derive(Clone, Copy)]
struct Gone {
    aabb: Aabb,
    look: Look,
    patina: f32,
}

impl Gone {
    fn of(block: &Block) -> Gone {
        Gone { aabb: block.aabb, look: block.look, patina: block.patina }
    }
}

/// A block gliding along `path` into a folder.
struct Gliding {
    block: Gone,
    path: Vec<Vec3>,
}

/// A moving block as a frame paints it: its box now, and how far it has faded (0…1).
pub(super) struct LiveBlock {
    pub(super) aabb: Aabb,
    pub(super) look: Look,
    pub(super) patina: f32,
    pub(super) fade: f32,
}

/// The folder a drop went to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DropHint {
    Item(ItemRef),
    /// A scan node of one scan version.
    Node {
        node: NodeId,
        tree: u64,
    },
    Behind(Behind),
}

#[derive(Default)]
pub(super) struct Live {
    /// Whether changes are shown (not with reduced motion), as of the last frame.
    pub(crate) on: bool,
    grown: Vec<Since<Grown>>,
    /// The growing blocks of the current scene, by block.
    grows: Vec<Since<BlockId>>,
    sinks: Vec<Since<Gone>>,
    glides: Vec<Since<Gliding>>,
    drop_hint: Option<Since<DropHint>>,
    /// Folders below the shown one an operation changed, waiting for the new scan.
    changed: Vec<PathBuf>,
}

/// The node of `tree` that `down` leads to below the shown folder.
pub(super) fn find_node(tree: &Tree, down: &Descent) -> Option<NodeId> {
    let (first, rest) = down.names().split_first()?;
    let mut node = tree.tops().find(|&n| tree.os_name(n) == first.as_os_str())?;
    for name in rest {
        node = tree.children(node).find(|&c| tree[c].is_folder() && tree.os_name(c) == name.as_os_str())?;
    }
    Some(node)
}

impl Live {
    /// Whether something still moves (another frame is needed); what is over is dropped.
    pub(crate) fn moving(&mut self, now: f64) -> bool {
        self.grown.retain(|g| g.age(now) < sm::LIVE_GROW);
        self.grows.retain(|g| g.age(now) < sm::LIVE_GROW);
        self.sinks.retain(|s| s.age(now) < sm::LIVE_SINK);
        self.glides.retain(|g| g.age(now) < sm::LIVE_GLIDE);
        !(self.grown.is_empty() && self.sinks.is_empty() && self.glides.is_empty())
    }

    /// How far block `b` has grown (1: it is not growing).
    pub(crate) fn grown(&self, b: BlockId, now: f64) -> f32 {
        if self.grows.is_empty() {
            return 1.0;
        }
        match self.grows.binary_search_by_key(&b, |g| g.what) {
            Ok(i) => 1.0 - (1.0 - self.grows[i].progress(now, sm::LIVE_GROW)).powi(3),
            Err(_) => 1.0,
        }
    }

    fn trim(&mut self) {
        let cut = |n: usize| n.saturating_sub(sm::LIVE_MAX);
        self.grown.drain(..cut(self.grown.len()));
        self.sinks.drain(..cut(self.sinks.len()));
        self.glides.drain(..cut(self.glides.len()));
    }

    /// The watcher changed the shown folder: called after `applied` reached the listing and before the view is
    /// built anew, so the scene (`sight`, built for `key` if it is current) still shows what was there, seen through
    /// `pr` in the view's `area`.
    pub(super) fn changes(
        &mut self,
        vcx: &ViewRead<'_>,
        (sight, key): (Sight<'_>, SceneKey),
        (pr, area): (&Projector, Rect),
        applied: &Applied,
    ) {
        let stage = sight.stage;
        if !is_landscape(vcx) || !self.on || !stage.is_current(key) {
            return;
        }
        let now = filemar_ui_base::anim::now();
        let arrivals = Arrivals::of(applied, sm::LIVE_MAX, |i| ItemFingerprint::of(&vcx.core.listing()[i]));
        let is_folder = |i: ItemIx| vcx.core.listing()[i].is_dir();
        let mut touched = applied.updated.iter().copied().filter(|&i| is_folder(i));
        let single = match (touched.next(), touched.next()) {
            (Some(one), None) => Some(DropHint::Item(vcx.core.content().item_ref(one))),
            _ => None,
        };
        let hint = self.drop_hint.filter(|h| f64::from(h.age(now)) < sm::LIVE_DROP_HINT).map(|h| h.what);
        let in_view = |b: BlockId| stage.in_view(b, pr, area);
        let target = hint.or(single).and_then(|t| sight.hint_block(vcx, key, t)).filter(|&t| in_view(t));
        let mut sinks = Vec::new();
        let mut glides = Vec::new();
        for item in arrivals.removed() {
            let Some(b) = stage.block_of_item(key, item) else { continue };
            let block = &stage.scene[b];
            let gone = Gone::of(block);
            match target.filter(|_| !block.is_platform() && in_view(b)).and_then(|t| glide_path(&stage.scene, b, t)) {
                Some(path) => glides.push(Since { what: Gliding { block: gone, path }, start: now }),
                None => sinks.push(Since { what: gone, start: now }),
            }
        }
        let grown = arrivals.added().map(|item| vcx.core.content().item_ref(item));
        self.sinks.extend(sinks);
        self.glides.extend(glides);
        self.grown.extend(grown.map(|r| Since { what: Grown::Item(r), start: now }));
        self.trim();
    }

    /// An operation changed `folders`: returns whether one below the shown folder needs a new scan of the
    /// subfolders (`scanned`: there is one), noting them for growing what came into them.
    pub(super) fn folders_changed(&mut self, vcx: &ViewRead<'_>, scanned: bool, folders: &[ItemPath]) -> bool {
        if !is_landscape(vcx) || !scanned {
            return false;
        }
        let shown = vcx.core.folder();
        let below: Vec<PathBuf> = folders
            .iter()
            .filter_map(ItemPath::local)
            .filter(|f| f.starts_with(shown) && f.as_path() != shown)
            .map(|f| f.to_path_buf())
            .collect();
        if below.is_empty() {
            return false;
        }
        if self.on {
            self.changed.extend(below);
        }
        true
    }

    /// A new scan `new` arrived (the sight's tree is still the old one): what came into the changed folders grows,
    /// what left them sinks.
    pub(super) fn new_tree(&mut self, vcx: &ViewRead<'_>, sight: Sight<'_>, key: SceneKey, new: &Tree) {
        let changed = std::mem::take(&mut self.changed);
        let Some(old) = sight.survey.tree.clone() else { return };
        if changed.is_empty() || !sight.stage.is_current(key) {
            return;
        }
        let (now, version) = (filemar_ui_base::anim::now(), sight.survey.tree_version + 1);
        for folder in &changed {
            let Some(down) = Descent::between(vcx.core.folder(), folder) else { continue };
            let (Some(was), Some(is)) = (find_node(&old, &down), find_node(new, &down)) else { continue };
            for c in new.children(is) {
                if !old.children(was).any(|o| old.os_name(o) == new.os_name(c)) {
                    self.grown.push(Since { what: Grown::Node { node: c, tree: version }, start: now });
                }
            }
            for o in old.children(was) {
                if new.children(is).any(|c| new.os_name(c) == old.os_name(o)) {
                    continue;
                }
                if let Some(b) = sight.stage.block_of_node(o) {
                    self.sinks.push(Since { what: Gone::of(&sight.stage.scene[b]), start: now });
                }
            }
        }
        self.trim();
    }

    /// Finds the growing items and nodes in the scene rebuilt for `key` (scan version `tree_version`).
    pub(super) fn rebuilt(&mut self, vcx: &ViewRead<'_>, stage: &Stage, key: SceneKey, tree_version: u64) {
        let mut grows = std::mem::take(&mut self.grows);
        grows.clear();
        for g in &self.grown {
            let b = match g.what {
                Grown::Item(r) => vcx.core.content().resolve(r).and_then(|item| stage.block_of_item(key, item)),
                Grown::Node { node, tree } => stage.block_of_node(node).filter(|_| tree == tree_version),
            };
            grows.extend(b.map(|b| Since { what: b, start: g.start }));
        }
        grows.sort_unstable_by_key(|g| g.what);
        grows.dedup_by_key(|g| g.what);
        self.grows = grows;
    }

    /// Adds the moving blocks to the frame's painting order `order` (files part from `files`, back to front).
    pub(super) fn entries(&self, order: &mut Vec<Seen<PaintEntry>>, files: usize, eye: Vec3, now: f64) {
        let sinks = (0..self.sinks.len()).map(MovingIx::Sink);
        let glides = (0..self.glides.len()).map(MovingIx::Glide);
        for ix in sinks.chain(glides) {
            let Some(block) = self.block(ix, now) else { continue };
            let dist = block.aabb.center().distance(eye);
            if dist > sm::DRAW_DISTANCE {
                continue;
            }
            let at = files + order[files..].partition_point(|v| v.dist > dist);
            order.insert(at, Seen { what: PaintEntry::Moving(ix), dist });
        }
    }

    /// The moving block `ix` as it is now.
    pub(super) fn block(&self, ix: MovingIx, now: f64) -> Option<LiveBlock> {
        match ix {
            MovingIx::Sink(k) => {
                let sink = self.sinks.get(k)?;
                let (a, k) = (sink.what.aabb, sink.progress(now, sm::LIVE_SINK));
                // A sinking block gets lower and fades as it goes.
                let top = a.max.y + (a.min.y - a.max.y) * k * k;
                let aabb = Aabb { min: a.min, max: vec3(a.max.x, top.max(a.min.y + 0.01), a.max.z) };
                Some(LiveBlock { aabb, look: sink.what.look, patina: sink.what.patina, fade: k })
            }
            MovingIx::Glide(k) => {
                let glide = self.glides.get(k)?;
                // A gliding block moves along its way, smaller.
                let k = glide.progress(now, sm::LIVE_GLIDE);
                let at = along(&glide.what.path, k * k * (3.0 - 2.0 * k));
                let h = sm::GLIDE_SIZE * 0.5;
                let aabb = Aabb { min: vec3(at.x - h, at.y, at.z - h), max: vec3(at.x + h, at.y + 2.0 * h, at.z + h) };
                let block = &glide.what.block;
                Some(LiveBlock { aabb, look: block.look, patina: block.patina, fade: 0.0 })
            }
        }
    }

    /// Notes where a drag over the landscape would drop (`hint`).
    pub(super) fn note_drop(&mut self, hint: Option<DropHint>) {
        self.drop_hint = hint.map(Since::now);
    }
}

/// The way a block glides from block `from` on the shown folder's platform into the platform `to`: up off its
/// platform, along the roads (out of the front towards the hinterland), onto the middle of `to`.
fn glide_path(scene: &Scene, from: BlockId, to: BlockId) -> Option<Vec<Vec3>> {
    let lift = |p: Vec3| vec3(p.x, p.y + sm::GLIDE_LIFT, p.z);
    // Out of the shown folder's front along the hinterland's road: back to its lane.
    let out = || Some(model::leg(scene, BlockId::ROOT)?.way.into_iter().rev().collect::<Vec<Vec3>>());
    let road = match scene[to].owner {
        Owner::Behind(Behind::Parent) => out()?,
        Owner::Behind(Behind::Sibling(_) | Behind::File(_)) => {
            // Along the lane, then on to the platform.
            let (mut way, leg) = (out()?, model::leg(scene, to)?.way);
            way.truncate(2);
            way.extend_from_slice(&leg[leg.len().saturating_sub(2)..]);
            way
        }
        Owner::Root | Owner::Row(_) | Owner::Node(_) => model::route(scene, to)?,
    };
    let block = scene[from].aabb;
    let target = scene[to].aabb;
    let top = |b: Aabb| vec3((b.min.x + b.max.x) * 0.5, b.max.y, (b.min.z + b.max.z) * 0.5);
    let mut path = vec![top(block), lift(top(block))];
    path.extend(road.into_iter().map(lift));
    path.push(lift(top(target)));
    path.push(top(target));
    Some(path)
}
