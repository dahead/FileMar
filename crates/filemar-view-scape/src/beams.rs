//! Search beams in the landscape: while type-ahead or the filter has text, a vertical light beam stands over every
//! match, also over the items found in the subfolders, and reaches high above the fog unfogged, so the overview
//! shows where in the tree something lies. Type-ahead looks for names starting with its text, the filter for names
//! containing it (or matching its wildcards); while it filters, the landscape keeps the subfolders with a match
//! below them. In the FSN view the filter moves nothing: everything stays in its place, what neither matches nor
//! leads to a match fades, the wires to the matches light up, and the next and previous match are a key away. The
//! matches are found once per text and scene; a frame only projects them.

use super::ground::{self, line_quad};
use super::paint::Frame;
use super::{SceneKey, Sight};
use crate::model::Found;
use crate::model::Owner;
use crate::model::Projector;
use crate::model::Scene;
use crate::model::{Vec3, vec3};
use crate::theme::{self as sm, ScapeColors};
use filemar_core::step::Step;
use filemar_fs::listing::TextFilter;
use filemar_fs::tree::NONE;
use filemar_fs::tree::Tree;
use filemar_view::view_cx::{FolderKeep, ViewMut, ViewRead};
use gpui::Window;
use std::collections::HashSet;
use std::ffi::OsString;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Beams {
    /// The blocks with a match (ascending).
    pub(crate) blocks: Vec<u32>,
    /// The FSN view's search: which blocks stay bright (empty: no search) and the lit wires' lines.
    found: Found,
    pub(crate) wires: Vec<(Vec3, Vec3)>,
    /// What they were found for: the text, whether it is a prefix (type-ahead), the scene.
    query: String,
    prefix: bool,
    scene: Option<SceneKey>,
    /// Buffer for a lowercase name.
    lower: String,
}

impl Beams {
    /// Finds the matches again when the text or the scene (`sight`, built for `key`) changed (the FSN view's count
    /// of them is shown in the filter's summary, so the bars are asked to follow).
    pub(super) fn update(&mut self, vcx: &mut ViewMut<'_>, sight: Sight<'_>, key: SceneKey) {
        let found = self.found(&vcx.read());
        let key = Some(key);
        let query = vcx.find_query();
        let same = match query {
            Some((text, prefix)) => self.scene == key && self.prefix == prefix && self.query == text,
            None => self.query.is_empty(),
        };
        if !same {
            self.blocks.clear();
            self.query.clear();
            self.found.clear();
            self.wires.clear();
            if let Some((text, prefix)) = query {
                (self.prefix, self.scene) = (prefix, key);
                self.query.push_str(text);
                self.find_beams(&vcx.read(), sight, text, prefix);
                if vcx.core.mode() == crate::FSN {
                    self.find_ways(&sight.stage.scene);
                }
            }
        }
        if self.found(&vcx.read()) != found {
            vcx.notify();
        }
    }

    /// The number of the FSN view's matches of the filter's text (`None`: not filtering in the FSN view).
    pub(crate) fn found(&self, vcx: &ViewRead<'_>) -> Option<usize> {
        (vcx.core.mode() == crate::FSN && !self.prefix && !self.query.is_empty()).then_some(self.blocks.len())
    }

    fn find_beams(&mut self, vcx: &ViewRead<'_>, sight: Sight<'_>, text: &str, prefix: bool) {
        let filter = if prefix { None } else { TextFilter::new(text) };
        let matches = |lower: &str| {
            if prefix { lower.starts_with(text) } else { filter.as_ref().is_some_and(|f| f.matches(lower)) }
        };
        let tree = sight.survey.tree.as_deref();
        for (b, block) in sight.stage.scene.blocks().iter().enumerate() {
            let hit = match block.owner {
                Owner::Root => false,
                Owner::Row(row) => {
                    vcx.core.shown().view().get(row as usize).is_some_and(|&i| matches(vcx.core.listing().lower(i)))
                }
                Owner::Node(n) => tree.is_some_and(|t| matches(t.lower(n))),
                Owner::Behind(0) => false,
                Owner::Behind(i) => {
                    self.lower.clear();
                    self.lower.extend(sight.survey.behind_name(i).chars().flat_map(char::to_lowercase));
                    matches(&self.lower)
                }
            };
            if hit {
                self.blocks.push(b as u32);
            }
        }
    }

    /// The FSN view's ways to the matches: what stays bright and the lines of the lit wires.
    fn find_ways(&mut self, scene: &Scene) {
        self.found.find(scene, &self.blocks);
        for &m in self.found.wires() {
            let way = scene.way(&scene.members()[m as usize]);
            self.wires.extend(way.windows(2).map(|w| (w[0], w[1])));
        }
    }

    /// Whether block `b` fades in the FSN view's search: it neither matches nor leads to a match.
    pub(super) fn faded(&self, b: u32) -> bool {
        self.found.faded(b)
    }

    /// Whether the FSN view's search has a match to go to.
    pub(crate) fn has_matches(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == crate::FSN && !self.blocks.is_empty()
    }

    /// The match one `step` from block `current` in the scene's order (the tree, depth first), wrapping around.
    pub(super) fn next_match(&self, current: u32, step: Step) -> Option<u32> {
        let hits = &self.blocks;
        let target = match step {
            Step::Next => hits.get(hits.partition_point(|&b| b <= current)).or(hits.first()),
            Step::Previous => {
                let before = hits.partition_point(|&b| b < current);
                before.checked_sub(1).and_then(|i| hits.get(i)).or(hits.last())
            }
        };
        target.copied()
    }
}

/// The scan's tree as what the landscape keeps while the list filters: the shown folder's subfolders (by name)
/// with a match of the filter's text somewhere below them, so the beams can show the matches in them.
pub(crate) struct TreeKeep(pub(crate) Arc<Tree>);

impl FolderKeep for TreeKeep {
    fn kept(&self, text: &str) -> HashSet<OsString> {
        let mut kept = HashSet::new();
        let tree = &self.0;
        let Some(filter) = TextFilter::new(text) else { return kept };
        let mut hit = vec![false; tree.tops() as usize];
        let mut lower = String::new();
        for n in tree.tops()..tree.nodes().len() as u32 {
            lower.clear();
            lower.extend(tree.name(n).chars().flat_map(char::to_lowercase));
            if !filter.matches(&lower) {
                continue;
            }
            let mut top = n;
            while tree.nodes()[top as usize].parent != NONE {
                top = tree.nodes()[top as usize].parent;
            }
            hit[top as usize] = true;
        }
        kept.extend((0..tree.tops()).filter(|&t| hit[t as usize]).map(|t| OsString::from(tree.name(t))));
        kept
    }
}

impl Frame<'_> {
    /// The beams: a soft glow, a bright lower part and a fainter upper part, each one path (GPUI's cost is per
    /// primitive), not fogged.
    pub(super) fn paint_beams(&self, window: &mut Window, pr: &Projector, c: &ScapeColors) {
        let (mut glow, mut core, mut upper) = (None, None, None);
        let eye = pr.eye();
        for &b in self.fx.beams.blocks.iter().take(sm::MAX_BEAMS) {
            let aabb = &self.stage.scene.blocks()[b as usize].aabb;
            let (x, z, y) = ((aabb.min.x + aabb.max.x) * 0.5, (aabb.min.z + aabb.max.z) * 0.5, aabb.max.y);
            let (base, mid, top) =
                (vec3(x, y, z), vec3(x, y + sm::BEAM_HEIGHT * 0.25, z), vec3(x, y + sm::BEAM_HEIGHT, z));
            let width = pr.pixels(sm::BEAM_WIDTH, base.distance(eye)).max(sm::BEAM_MIN_PIXELS);
            for (a, b, part) in [(base, mid, &mut core), (mid, top, &mut upper)] {
                if let Some((sa, sb)) = pr.segment(a, b) {
                    line_quad(part, sa, sb, width);
                    line_quad(&mut glow, sa, sb, width * sm::BEAM_GLOW);
                }
            }
        }
        ground::paint(window, glow, c.beam_glow);
        ground::paint(window, upper, c.beam_upper);
        ground::paint(window, core, c.beam);
    }
}
