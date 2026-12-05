//! The watcher's changes in the landscape: a new block grows out of its platform, a deleted one sinks into it, and
//! one moved into a folder whose platform is in the scene glides along the roads into it when both are in view (the
//! folder a drop went to shortly before, else the one folder the same batch of changes touched). A rename (gone
//! and new with the same time, size and kind) does neither. An operation that changed a folder below the shown one
//! scans the subfolders again, so a drop into a scanned subfolder shows up there, growing too. None of it runs
//! with reduced motion, and nothing is drawn once it is over. Sinking and gliding blocks join the frame's painting
//! order as entries numbered from [`LIVE_BASE`], so nearer blocks still cover them.

use super::sight::{Sight, names};
use super::{SceneKey, Stage, is_landscape};
use crate::model;
use crate::model::{Aabb, Vec3, along, vec3};
use crate::model::{Look, Owner};
use crate::model::{Projector, Scene};
use crate::theme as sm;
use filemar_fs::listing::Applied;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::LocalPath;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::Tree;
use filemar_ui_base::geom::Rect;
use filemar_view::core::ItemRef;
use filemar_view::view_cx::ViewRead;
use std::ffi::OsString;
use std::path::PathBuf;

/// What tells a removed item and an added one apart as a rename: time, size and folder or not.
type LiveKey = (Option<Timestamp>, u64, bool);

/// Painting entries from here on are live blocks: sinking ones first, then gliding ones.
pub(super) const LIVE_BASE: u32 = u32::MAX - 4 * sm::LIVE_MAX as u32;

/// Something that grows: a list item, or a scan node of one scan version.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Grown {
    Item(ItemRef),
    Node(u32, u64),
}

/// A block on its way: sinking into its platform, or gliding along `path` into a folder.
pub(super) struct Moving {
    start: f64,
    aabb: Aabb,
    look: Look,
    patina: f32,
    path: Vec<Vec3>,
}

/// The folder a drop went to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DropHint {
    Item(ItemRef),
    Node(u32, u64),
    Behind(u32),
}

#[derive(Default)]
pub(super) struct Live {
    /// Whether changes are shown (not with reduced motion), as of the last frame.
    pub(crate) on: bool,
    grown: Vec<(Grown, f64)>,
    /// The growing blocks of the current scene, by block.
    grows: Vec<(u32, f64)>,
    sinks: Vec<Moving>,
    glides: Vec<Moving>,
    drop_hint: Option<(DropHint, f64)>,
    /// Folders below the shown one an operation changed, waiting for the new scan.
    changed: Vec<PathBuf>,
}

/// The node of `tree` that the folder names `down` lead to below the shown folder.
pub(super) fn find_node(tree: &Tree, down: &[OsString]) -> Option<u32> {
    let (first, rest) = down.split_first()?;
    let mut node = (0..tree.tops()).find(|&n| tree.os_name(n) == first.as_os_str())?;
    for name in rest {
        node = tree
            .children(node)
            .find(|&c| tree.nodes()[c as usize].is_folder() && tree.os_name(c) == name.as_os_str())?;
    }
    Some(node)
}

impl Live {
    /// Whether something still moves (another frame is needed); what is over is dropped.
    pub(crate) fn moving(&mut self, now: f64) -> bool {
        let age = |start: f64| (now - start) as f32;
        self.grown.retain(|g| age(g.1) < sm::LIVE_GROW);
        self.grows.retain(|g| age(g.1) < sm::LIVE_GROW);
        self.sinks.retain(|s| age(s.start) < sm::LIVE_SINK);
        self.glides.retain(|g| age(g.start) < sm::LIVE_GLIDE);
        !(self.grown.is_empty() && self.sinks.is_empty() && self.glides.is_empty())
    }

    /// How far block `b` has grown (1: it is not growing).
    pub(crate) fn grown(&self, b: u32, now: f64) -> f32 {
        if self.grows.is_empty() {
            return 1.0;
        }
        match self.grows.binary_search_by_key(&b, |g| g.0) {
            Ok(i) => {
                let k = (((now - self.grows[i].1) as f32) / sm::LIVE_GROW).clamp(0.0, 1.0);
                1.0 - (1.0 - k).powi(3)
            }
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
        let key_of = |i: ItemIx| {
            let it = &vcx.core.listing()[i];
            (it.modified, it.size, it.is_dir())
        };
        let gone: Vec<(ItemIx, LiveKey)> = applied.removed.iter().take(sm::LIVE_MAX).map(|&i| (i, key_of(i))).collect();
        let came: Vec<(ItemIx, LiveKey)> = applied.added.iter().take(sm::LIVE_MAX).map(|&i| (i, key_of(i))).collect();
        let renamed = |k: &LiveKey, other: &[(ItemIx, LiveKey)]| other.iter().any(|o| o.1 == *k);
        let is_folder = |i: ItemIx| vcx.core.listing()[i].is_dir();
        let mut touched = applied.updated.iter().copied().filter(|&i| is_folder(i));
        let single = match (touched.next(), touched.next()) {
            (Some(one), None) => Some(DropHint::Item(vcx.core.content().item_ref(one))),
            _ => None,
        };
        let hint = self.drop_hint.filter(|h| now - h.1 < sm::LIVE_DROP_HINT).map(|h| h.0);
        let in_view = |b: u32| stage.in_view(b, pr, area);
        let target = hint.or(single).and_then(|t| sight.hint_block(vcx, key, t)).filter(|&t| in_view(t));
        let mut sinks = Vec::new();
        let mut glides = Vec::new();
        for (item, k) in &gone {
            if renamed(k, &came) {
                continue;
            }
            let Some(b) = stage.block_of_item(key, *item) else { continue };
            let block = stage.scene.blocks()[b as usize];
            let moving = |path| Moving { start: now, aabb: block.aabb, look: block.look, patina: block.patina, path };
            match target.filter(|_| !block.is_platform() && in_view(b)).and_then(|t| glide_path(&stage.scene, b, t)) {
                Some(path) => glides.push(moving(path)),
                None => sinks.push(moving(Vec::new())),
            }
        }
        let grown = came.iter().filter(|(_, k)| !renamed(k, &gone)).map(|(item, _)| vcx.core.content().item_ref(*item));
        self.sinks.extend(sinks);
        self.glides.extend(glides);
        self.grown.extend(grown.map(|r| (Grown::Item(r), now)));
        self.trim();
    }

    /// An operation changed `folders`: returns whether one below the shown folder needs a new scan of the
    /// subfolders (`scanned`: there is one), noting them for growing what came into them.
    pub(super) fn folders_changed(&mut self, vcx: &ViewRead<'_>, scanned: bool, folders: &[LocalPath]) -> bool {
        if !is_landscape(vcx) || !scanned {
            return false;
        }
        let shown = vcx.core.folder();
        let below: Vec<PathBuf> =
            folders.iter().filter(|f| f.starts_with(shown) && f.as_path() != shown).map(|f| f.to_path_buf()).collect();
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
            let Ok(rel) = folder.strip_prefix(vcx.core.folder()) else { continue };
            let down = names(rel);
            let (Some(was), Some(is)) = (find_node(&old, &down), find_node(new, &down)) else { continue };
            for c in new.children(is) {
                if !old.children(was).any(|o| old.os_name(o) == new.os_name(c)) {
                    self.grown.push((Grown::Node(c, version), now));
                }
            }
            for o in old.children(was) {
                if new.children(is).any(|c| new.os_name(c) == old.os_name(o)) {
                    continue;
                }
                if let Some(b) = sight.stage.block_of_node(o) {
                    let block = sight.stage.scene.blocks()[b as usize];
                    let (aabb, look, patina) = (block.aabb, block.look, block.patina);
                    self.sinks.push(Moving { start: now, aabb, look, patina, path: Vec::new() });
                }
            }
        }
        self.trim();
    }

    /// Finds the growing items and nodes in the scene rebuilt for `key` (scan version `tree_version`).
    pub(super) fn rebuilt(&mut self, vcx: &ViewRead<'_>, stage: &Stage, key: SceneKey, tree_version: u64) {
        let mut grows = std::mem::take(&mut self.grows);
        grows.clear();
        for &(g, start) in &self.grown {
            let b = match g {
                Grown::Item(r) => vcx.core.content().resolve(r).and_then(|item| stage.block_of_item(key, item)),
                Grown::Node(n, version) if version == tree_version => stage.block_of_node(n),
                Grown::Node(..) => None,
            };
            grows.extend(b.map(|b| (b, start)));
        }
        grows.sort_unstable_by_key(|g| g.0);
        grows.dedup_by_key(|g| g.0);
        self.grows = grows;
    }

    /// Adds the live blocks to the frame's painting order (files part from `files`, back to front).
    pub(super) fn entries(&self, visible: &mut Vec<(u32, f32)>, files: usize, eye: Vec3, now: f64) {
        let moving = self.sinks.iter().chain(&self.glides).enumerate();
        for (k, m) in moving {
            let dist = live_aabb(m, now, k >= self.sinks.len()).center().distance(eye);
            if dist > sm::DRAW_DISTANCE {
                continue;
            }
            let at = files + visible[files..].partition_point(|v| v.1 > dist);
            visible.insert(at, (LIVE_BASE + k as u32, dist));
        }
    }

    /// Live painting entry `k`: its box now, look, patina and how far it has faded (0…1).
    pub(super) fn block(&self, k: u32, now: f64) -> Option<(Aabb, Look, f32, f32)> {
        let k = k as usize;
        let (m, glides) = match self.sinks.get(k) {
            Some(m) => (m, false),
            None => (self.glides.get(k - self.sinks.len())?, true),
        };
        let fade = if glides { 0.0 } else { (((now - m.start) as f32) / sm::LIVE_SINK).clamp(0.0, 1.0) };
        Some((live_aabb(m, now, glides), m.look, m.patina, fade))
    }

    /// Notes where a drag over the landscape would drop (`hint`).
    pub(super) fn note_drop(&mut self, hint: Option<DropHint>) {
        self.drop_hint = hint.map(|h| (h, filemar_ui_base::anim::now()));
    }
}

/// Where live block `m` is now: a sinking one lower, a gliding one along its way and smaller.
fn live_aabb(m: &Moving, now: f64, glides: bool) -> Aabb {
    let a = m.aabb;
    if !glides {
        let k = (((now - m.start) as f32) / sm::LIVE_SINK).clamp(0.0, 1.0);
        let top = a.max.y + (a.min.y - a.max.y) * k * k;
        return Aabb { min: a.min, max: vec3(a.max.x, top.max(a.min.y + 0.01), a.max.z) };
    }
    let k = (((now - m.start) as f32) / sm::LIVE_GLIDE).clamp(0.0, 1.0);
    let at = along(&m.path, k * k * (3.0 - 2.0 * k));
    let h = sm::GLIDE_SIZE * 0.5;
    Aabb { min: vec3(at.x - h, at.y, at.z - h), max: vec3(at.x + h, at.y + 2.0 * h, at.z + h) }
}

/// The way a block glides from block `from` on the shown folder's platform into the platform `to`: up off its
/// platform, along the roads (out of the front towards the hinterland), onto the middle of `to`.
fn glide_path(scene: &Scene, from: u32, to: u32) -> Option<Vec<Vec3>> {
    let lift = |p: Vec3| vec3(p.x, p.y + sm::GLIDE_LIFT, p.z);
    let road = match scene.blocks()[to as usize].owner {
        Owner::Behind(i) => {
            // Out of the shown folder's front along the hinterland's road: back to its lane, then on.
            let (_, root_leg) = model::leg(scene, 0)?;
            let mut way: Vec<Vec3> = root_leg.iter().rev().copied().collect();
            if i != 0 {
                let (_, leg) = model::leg(scene, to)?;
                way.truncate(2);
                way.extend_from_slice(&leg[leg.len().saturating_sub(2)..]);
            }
            way
        }
        _ => model::route(scene, to)?,
    };
    let block = scene.blocks()[from as usize].aabb;
    let target = scene.blocks()[to as usize].aabb;
    let top = |b: Aabb| vec3((b.min.x + b.max.x) * 0.5, b.max.y, (b.min.z + b.max.z) * 0.5);
    let mut path = vec![top(block), lift(top(block))];
    path.extend(road.into_iter().map(lift));
    path.push(lift(top(target)));
    path.push(top(target));
    Some(path)
}
