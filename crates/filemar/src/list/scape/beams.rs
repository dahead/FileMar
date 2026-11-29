//! Search beams in the landscape: while type-ahead or the filter has text, a vertical light beam stands over every
//! match, also over the items found in the subfolders, and reaches high above the fog unfogged, so the overview
//! shows where in the tree something lies. Type-ahead looks for names starting with its text, the filter for names
//! containing it (or matching its wildcards); while it filters, the landscape keeps the subfolders with a match
//! below them. In the FSN view the filter moves nothing: everything stays in its place, what neither matches nor
//! leads to a match fades, the wires to the matches light up, and the next and previous match are a key away. The
//! matches are found once per text and scene; a frame only projects them.

use super::super::FileList;
use super::Scape;
use super::ground::{self, line_quad};
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_core::settings::ViewMode;
use filemar_fs::listing::TextFilter;
use filemar_scenes::scape::Found;
use filemar_scenes::scape::NONE;
use filemar_scenes::scape::Owner;
use filemar_scenes::scape::Projector;
use filemar_scenes::scape::{Vec3, vec3};
use gpui::{Context, Window};
use std::collections::HashSet;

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
    scene: Option<super::SceneKey>,
    /// Buffer for a lowercase name.
    lower: String,
}

impl Scape {
    /// Finds the matches again when the text or the scene changed (the FSN view's count of them is shown in the
    /// filter's summary, so the bars are asked to follow).
    pub(super) fn update_beams(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let found = self.found(&vcx.read());
        let mut beams = std::mem::take(&mut self.fx.beams);
        let key = Some(self.scene_key(&vcx.read()));
        let query = vcx.beam_query();
        let same = match query {
            Some((text, prefix)) => beams.scene == key && beams.prefix == prefix && beams.query == text,
            None => beams.query.is_empty(),
        };
        if !same {
            beams.blocks.clear();
            beams.query.clear();
            beams.found.clear();
            beams.wires.clear();
            if let Some((text, prefix)) = query {
                (beams.prefix, beams.scene) = (prefix, key);
                beams.query.push_str(text);
                self.find_beams(&vcx.read(), text, prefix, &mut beams);
                if vcx.core.mode() == ViewMode::Fsn {
                    self.find_ways(&mut beams);
                }
            }
        }
        self.fx.beams = beams;
        if self.found(&vcx.read()) != found {
            cx.notify();
        }
    }

    /// The number of the FSN view's matches of the filter's text (`None`: not filtering in the FSN view).
    pub(in crate::list) fn found(&self, vcx: &ViewRead<'_>) -> Option<usize> {
        let b = &self.fx.beams;
        (vcx.core.mode() == ViewMode::Fsn && !b.prefix && !b.query.is_empty()).then_some(b.blocks.len())
    }

    fn find_beams(&self, vcx: &ViewRead<'_>, text: &str, prefix: bool, beams: &mut Beams) {
        let filter = if prefix { None } else { TextFilter::new(text) };
        let matches = |lower: &str| {
            if prefix { lower.starts_with(text) } else { filter.as_ref().is_some_and(|f| f.matches(lower)) }
        };
        let tree = self.survey.tree.as_deref();
        for (b, block) in self.stage.scene.blocks().iter().enumerate() {
            let hit = match block.owner {
                Owner::Root => false,
                Owner::Row(row) => {
                    vcx.core.shown().view().get(row as usize).is_some_and(|&i| matches(vcx.core.listing().lower(i)))
                }
                Owner::Node(n) => tree.is_some_and(|t| matches(t.lower(n))),
                Owner::Behind(0) => false,
                Owner::Behind(i) => {
                    beams.lower.clear();
                    beams.lower.extend(self.behind_name(i).chars().flat_map(char::to_lowercase));
                    matches(&beams.lower)
                }
            };
            if hit {
                beams.blocks.push(b as u32);
            }
        }
    }

    /// The FSN view's ways to the matches: what stays bright and the lines of the lit wires.
    fn find_ways(&self, beams: &mut Beams) {
        let scene = &self.stage.scene;
        beams.found.find(scene, &beams.blocks);
        for &m in beams.found.wires() {
            let way = scene.way(&scene.members()[m as usize]);
            beams.wires.extend(way.windows(2).map(|w| (w[0], w[1])));
        }
    }

    /// Whether block `b` fades in the FSN view's search: it neither matches nor leads to a match.
    pub(super) fn search_faded(&self, b: u32) -> bool {
        self.fx.beams.found.faded(b)
    }

    /// Whether the FSN view's search has a match to go to.
    pub(in crate::list) fn has_matches(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == ViewMode::Fsn && !self.fx.beams.blocks.is_empty()
    }

    /// Next (`forward`) or previous match after the current object in the scene's order (the tree, depth first),
    /// wrapping around: it is selected and flies to the middle of the view.
    pub(in crate::list) fn go_to_match(&mut self, vcx: &mut ViewMut<'_>, forward: bool, cx: &mut Context<FileList>) {
        let hits = &self.fx.beams.blocks;
        if vcx.core.mode() != ViewMode::Fsn || hits.is_empty() || self.stage.built != Some(self.scene_key(&vcx.read()))
        {
            return;
        }
        let current = self.current(&vcx.read());
        let target = if forward {
            hits.get(hits.partition_point(|&b| b <= current)).or(hits.first())
        } else {
            let before = hits.partition_point(|&b| b < current);
            before.checked_sub(1).and_then(|i| hits.get(i)).or(hits.last())
        };
        if let Some(&b) = target {
            vcx.core.viewport_mut().set_keyboard_focus(true);
            self.go_to(vcx, b, cx);
        }
    }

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

    /// The shown folder's subfolders (by name) with a match of the filter's text somewhere below them: the
    /// landscape keeps them while it filters, so the beams can show the matches in them.
    pub(in crate::list) fn deep_matches(&self, vcx: &ViewRead<'_>) -> HashSet<String> {
        let mut kept = HashSet::new();
        // The FSN view keeps every item while it filters.
        let text = vcx.filter_text().filter(|_| !vcx.has_quick_filter());
        let applies = self.is_landscape(vcx) && vcx.core.mode() != ViewMode::Fsn && text.is_some();
        let Some(tree) = self.survey.tree.as_deref().filter(|_| applies) else { return kept };
        let Some(filter) = TextFilter::new(text.unwrap_or_default()) else { return kept };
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
        kept.extend((0..tree.tops()).filter(|&t| hit[t as usize]).map(|t| tree.name(t).to_owned()));
        kept
    }
}
