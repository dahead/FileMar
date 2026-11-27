//! Search beams in the landscape: while type-ahead or the filter has text, a vertical light beam stands over every
//! match, also over the items found in the subfolders, and reaches high above the fog unfogged, so the overview
//! shows where in the tree something lies. Type-ahead looks for names starting with its text, the filter for names
//! containing it (or matching its wildcards); while it filters, the landscape keeps the subfolders with a match
//! below them. In the FSN view the filter moves nothing: everything stays in its place, what neither matches nor
//! leads to a match fades, the wires to the matches light up, and the next and previous match are a key away. The
//! matches are found once per text and scene; a frame only projects them.

use super::super::FileList;
use super::super::search::Scope;
use super::ground::{self, line_quad};
use crate::theme::metrics as m;
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_core::listing::filter::TextFilter;
use filemar_core::scape::found::Found;
use filemar_core::scape::math::{Vec3, vec3};
use filemar_core::scape::project::Projector;
use filemar_core::scape::scan::NONE;
use filemar_core::scape::scene::Owner;
use gpui::{Context, Window};
use std::collections::HashSet;
use std::time::Duration;

#[derive(Default)]
pub(super) struct Beams {
    /// The blocks with a match (ascending).
    pub blocks: Vec<u32>,
    /// The FSN view's search: which blocks stay bright (empty: no search) and the lit wires' lines.
    found: Found,
    pub wires: Vec<(Vec3, Vec3)>,
    /// What they were found for: the text, whether it is a prefix (type-ahead), the scene.
    query: String,
    prefix: bool,
    scene: Option<super::SceneKey>,
    /// Buffer for a lowercase name.
    lower: String,
}

impl FileList {
    /// The text the beams look for and whether it is a prefix: what type-ahead collects while it is typed, else
    /// the filter's text.
    pub(in crate::list) fn scape_beam_query(&self) -> Option<(&str, bool)> {
        if let Some(text) = self.type_ahead.active() {
            return Some((text, true));
        }
        let filtering = self.find.scope == Scope::Folder && !self.find.text.trim().is_empty();
        filtering.then_some((self.find.text.as_str(), false))
    }

    /// Finds the matches again when the text or the scene changed (the FSN view's count of them is shown in the
    /// filter's summary, so the bars are asked to follow).
    pub(super) fn scape_update_beams(&mut self, cx: &mut Context<Self>) {
        let found = self.fsn_found();
        let mut beams = std::mem::take(&mut self.views.scape.beams);
        let key = Some(self.scape_key());
        let query = self.scape_beam_query();
        let same = match query {
            Some((text, prefix)) => beams.scene == key && beams.prefix == prefix && beams.query == text,
            None => beams.query.is_empty(),
        };
        if !same {
            beams.blocks.clear();
            beams.query.clear();
            beams.found.bright.clear();
            beams.wires.clear();
            if let Some((text, prefix)) = query {
                (beams.prefix, beams.scene) = (prefix, key);
                beams.query.push_str(text);
                self.scape_find_beams(text, prefix, &mut beams);
                if self.is_fsn() {
                    self.fsn_find_ways(&mut beams);
                }
            }
        }
        self.views.scape.beams = beams;
        if self.fsn_found() != found {
            cx.notify();
        }
    }

    /// The number of the FSN view's matches of the filter's text (`None`: not filtering in the FSN view).
    pub fn fsn_found(&self) -> Option<usize> {
        let b = &self.views.scape.beams;
        (self.is_fsn() && !b.prefix && !b.query.is_empty()).then_some(b.blocks.len())
    }

    fn scape_find_beams(&self, text: &str, prefix: bool, beams: &mut Beams) {
        let filter = if prefix { None } else { TextFilter::new(text) };
        let matches = |lower: &str| {
            if prefix { lower.starts_with(text) } else { filter.as_ref().is_some_and(|f| f.matches(lower)) }
        };
        let tree = self.views.scape.tree.as_deref();
        for (b, block) in self.views.scape.scene.blocks.iter().enumerate() {
            let hit = match block.owner {
                Owner::Root => false,
                Owner::Row(row) => {
                    self.core.view.get(row as usize).is_some_and(|&i| matches(self.core.listing.lower(i as usize)))
                }
                Owner::Node(n) => tree.is_some_and(|t| matches(t.lower(n))),
                Owner::Behind(0) => false,
                Owner::Behind(i) => {
                    beams.lower.clear();
                    beams.lower.extend(self.scape_behind_name(i).chars().flat_map(char::to_lowercase));
                    matches(&beams.lower)
                }
            };
            if hit {
                beams.blocks.push(b as u32);
            }
        }
    }

    /// The FSN view's ways to the matches: what stays bright and the lines of the lit wires.
    fn fsn_find_ways(&self, beams: &mut Beams) {
        let scene = &self.views.scape.scene;
        scene.find_ways(&beams.blocks, &mut beams.found);
        for &m in &beams.found.wires {
            let way = scene.way(&scene.members[m as usize]);
            beams.wires.extend(way.windows(2).map(|w| (w[0], w[1])));
        }
    }

    /// Whether block `b` fades in the FSN view's search: it neither matches nor leads to a match.
    pub(super) fn scape_search_faded(&self, b: u32) -> bool {
        self.views.scape.beams.found.bright.get(b as usize).is_some_and(|&bright| !bright)
    }

    /// Whether the FSN view's search has a match to go to.
    pub fn has_fsn_matches(&self) -> bool {
        (self.is_fsn() && !self.views.scape.beams.blocks.is_empty()) || self.metro_has_matches()
    }

    /// Next (`forward`) or previous match after the current object in the scene's order (the tree, depth first),
    /// wrapping around: it is selected and flies to the middle of the view.
    pub fn fsn_go_to_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.is_metro() {
            return self.metro_go_to_match(forward, cx);
        }
        let hits = &self.views.scape.beams.blocks;
        if !self.is_fsn() || hits.is_empty() || self.views.scape.built != Some(self.scape_key()) {
            return;
        }
        let current = self.fsn_current();
        let target = if forward {
            hits.get(hits.partition_point(|&b| b <= current)).or(hits.first())
        } else {
            let before = hits.partition_point(|&b| b < current);
            before.checked_sub(1).and_then(|i| hits.get(i)).or(hits.last())
        };
        if let Some(&b) = target {
            self.core.keyboard_focus = true;
            self.fsn_go_to(b, cx);
        }
    }

    /// Type-ahead took a key in the landscape, the timeline or the metro map: its beams, its light or the map's
    /// faded stations go out with it, so a frame is asked for when it expires.
    pub(in crate::list) fn scape_type_ahead_typed(&self, cx: &mut Context<Self>) {
        if !self.is_landscape() && !self.is_timeline() && !self.is_metro() {
            return;
        }
        cx.notify();
        let expiry = Duration::from_secs_f64(m::TYPE_AHEAD_RESET) + Duration::from_millis(20);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(expiry).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// The beams: a soft glow, a bright lower part and a fainter upper part, each one path (GPUI's cost is per
    /// primitive), not fogged.
    pub(super) fn paint_beams(&self, window: &mut Window, pr: &Projector, c: &ScapeColors) {
        let (mut glow, mut core, mut upper) = (None, None, None);
        let eye = pr.eye();
        for &b in self.views.scape.beams.blocks.iter().take(sm::MAX_BEAMS) {
            let aabb = &self.views.scape.scene.blocks[b as usize].aabb;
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
    pub(in crate::list) fn scape_deep_matches(&self) -> HashSet<String> {
        let mut kept = HashSet::new();
        // The FSN view keeps every item while it filters.
        let applies =
            self.is_landscape() && !self.is_fsn() && self.find.scope == Scope::Folder && self.find.quick.is_empty();
        let Some(tree) = self.views.scape.tree.as_deref().filter(|_| applies) else { return kept };
        let Some(filter) = TextFilter::new(&self.find.text) else { return kept };
        let mut hit = vec![false; tree.tops as usize];
        let mut lower = String::new();
        for n in tree.tops..tree.nodes.len() as u32 {
            lower.clear();
            lower.extend(tree.name(n).chars().flat_map(char::to_lowercase));
            if !filter.matches(&lower) {
                continue;
            }
            let mut top = n;
            while tree.nodes[top as usize].parent != NONE {
                top = tree.nodes[top as usize].parent;
            }
            hit[top as usize] = true;
        }
        kept.extend((0..tree.tops).filter(|&t| hit[t as usize]).map(|t| tree.name(t).to_owned()));
        kept
    }
}
