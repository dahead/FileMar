//! Search beams in the landscape: while type-ahead or the filter has text, a vertical light beam stands over every
//! match, also over the items found in the subfolders, and reaches high above the fog unfogged, so the overview
//! shows where in the tree something lies. Type-ahead looks for names starting with its text, the filter for names
//! containing it (or matching its wildcards); while it filters, the landscape keeps the subfolders with a match
//! below them. The matches are found once per text and scene; a frame only projects them.

use super::super::FileList;
use super::super::search::Scope;
use super::ground::{self, line_quad};
use crate::theme::metrics as m;
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_core::listing::filter::TextFilter;
use filemar_core::scape::math::vec3;
use filemar_core::scape::project::Projector;
use filemar_core::scape::scan::NONE;
use filemar_core::scape::scene::Owner;
use gpui::{Context, Window};
use std::collections::HashSet;
use std::time::Duration;

#[derive(Default)]
pub(super) struct Beams {
    /// The blocks with a match.
    blocks: Vec<u32>,
    /// What they were found for: the text, whether it is a prefix (type-ahead), the scene.
    query: String,
    prefix: bool,
    scene: Option<(u64, u64, u64, usize)>,
    /// Buffer for a lowercase name.
    lower: String,
}

impl FileList {
    /// The text the beams look for and whether it is a prefix: what type-ahead collects while it is typed, else
    /// the filter's text.
    fn scape_beam_query(&self) -> Option<(&str, bool)> {
        if let Some(text) = self.type_ahead.active() {
            return Some((text, true));
        }
        let filtering = self.find.scope == Scope::Folder && !self.find.text.trim().is_empty();
        filtering.then_some((self.find.text.as_str(), false))
    }

    /// Finds the matches again when the text or the scene changed.
    pub(super) fn scape_update_beams(&mut self) {
        let mut beams = std::mem::take(&mut self.scape.beams);
        let key = Some(self.scape_key());
        let query = self.scape_beam_query();
        let same = match query {
            Some((text, prefix)) => beams.scene == key && beams.prefix == prefix && beams.query == text,
            None => beams.query.is_empty(),
        };
        if !same {
            beams.blocks.clear();
            beams.query.clear();
            if let Some((text, prefix)) = query {
                (beams.prefix, beams.scene) = (prefix, key);
                beams.query.push_str(text);
                self.scape_find_beams(text, prefix, &mut beams);
            }
        }
        self.scape.beams = beams;
    }

    fn scape_find_beams(&self, text: &str, prefix: bool, beams: &mut Beams) {
        let filter = if prefix { None } else { TextFilter::new(text) };
        let matches = |lower: &str| {
            if prefix { lower.starts_with(text) } else { filter.as_ref().is_some_and(|f| f.matches(lower)) }
        };
        let tree = self.scape.tree.as_deref();
        for (b, block) in self.scape.scene.blocks.iter().enumerate() {
            let hit = match block.owner {
                Owner::Root => false,
                Owner::Row(row) => {
                    self.view.get(row as usize).is_some_and(|&i| matches(self.listing.lower(i as usize)))
                }
                Owner::Node(n) => tree.is_some_and(|t| {
                    beams.lower.clear();
                    beams.lower.extend(t.name(n).chars().flat_map(char::to_lowercase));
                    matches(&beams.lower)
                }),
                Owner::Behind(0) => false,
                Owner::Behind(i) => {
                    beams.lower.clear();
                    beams.lower.extend(self.scape_behind_name(i).chars().flat_map(char::to_lowercase));
                    matches(&beams.lower)
                }
            };
            if hit {
                beams.blocks.push(b as u32);
                if beams.blocks.len() == sm::MAX_BEAMS {
                    break;
                }
            }
        }
    }

    /// Type-ahead took a key in the landscape or the timeline: its beams or its light go out with it, so a frame is
    /// asked for when it expires.
    pub(in crate::list) fn scape_type_ahead_typed(&self, cx: &mut Context<Self>) {
        if !self.is_landscape() && !self.is_timeline() {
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
        for &b in &self.scape.beams.blocks {
            let aabb = &self.scape.scene.blocks[b as usize].aabb;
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
        let applies = self.is_landscape() && self.find.scope == Scope::Folder && self.find.quick.is_empty();
        let Some(tree) = self.scape.tree.as_deref().filter(|_| applies) else { return kept };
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
