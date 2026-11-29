//! The landscape's texts: the labels of the near and the marked blocks, the information panel about the hovered or
//! focused item, and the controls' hint.

use crate::format;
use crate::list::geom::{Rect, V2, v2};
use crate::list::scape::Scape;
use crate::list::scape::live::LIVE_BASE;
use crate::list::text::{Painter, Size, faded};
use crate::list::view_cx::ViewRead;
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_core::settings::ViewMode;
use filemar_i18n::t;
use filemar_scenes::scape::Projector;
use filemar_scenes::scape::{Look, Owner};
use gpui::Rgba;

/// Labels wider than this are shortened in the middle.
const LABEL_MAX: f32 = 260.0;
const PAD: f32 = 4.0;

impl Scape {
    /// Labels of the nearest platforms and files (and always of the hovered, selected and focused items and of the
    /// folder the chosen road starts at), far ones first so near ones stay readable. The chosen road's subfolders
    /// have their names on the road instead.
    pub(super) fn paint_labels(
        &self,
        vcx: &ViewRead<'_>,
        pt: &mut Painter,
        pr: &Projector,
        visible: &[(u32, f32)],
        labels: &mut Vec<(u32, f32)>,
        c: &ScapeColors,
    ) {
        labels.clear();
        let mut files = 0;
        for &(b, dist) in visible.iter().rev() {
            if b >= LIVE_BASE {
                continue;
            }
            let block = &self.stage.scene.blocks()[b as usize];
            if block.is_platform() && self.on_road(b) {
                continue;
            }
            let marked = self.hover.is_hovered(b)
                || matches!(block.owner, Owner::Root | Owner::Behind(0))
                || self.road_parent(b)
                || self.is_selected(vcx, block.owner);
            let near = if block.is_platform() {
                dist < sm::PLATFORM_LABEL_DISTANCE
            } else {
                dist < sm::FILE_LABEL_DISTANCE && files < sm::MAX_FILE_LABELS
            };
            // The FSN view's search leaves the faded objects unnamed.
            if (near && !self.search_faded(b)) || marked {
                files += usize::from(!block.is_platform());
                labels.push((b, dist));
            }
        }
        labels.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        for &(b, dist) in labels.iter() {
            let block = &self.stage.scene.blocks()[b as usize];
            let Some(anchor) = pr.point(block.label_anchor()) else { continue };
            let marked = self.hover.is_hovered(b) || self.is_selected(vcx, block.owner);
            let text = if marked { c.accent } else { c.label_text };
            let alpha =
                if block.is_platform() { (1.0 - dist / sm::PLATFORM_LABEL_DISTANCE).clamp(0.4, 1.0) } else { 1.0 };
            // The anchor is the label's bottom middle.
            let center = v2(anchor[0], anchor[1] - pt.line_height(Size::Body) / 2.0);
            label(pt, self.name(vcx, block.owner), center, text, faded(c.label_bg, alpha), None);
        }
    }

    /// The panel about the hovered item (else the focused one) at the bottom left, and the controls at the bottom
    /// right. The FSN view shows everything about its items by their shapes and colors and has no panel.
    pub(super) fn paint_info(&self, vcx: &ViewRead<'_>, pt: &mut Painter, area: Rect, c: &ScapeColors) {
        let panel = if vcx.core.mode() == ViewMode::Fsn { None } else { self.paint_item_panel(vcx, pt, area, c) };
        let panel_right = panel.unwrap_or(area.left() + 300.0);
        let hint = if vcx.core.mode() == ViewMode::Fsn { t("scape.fsn_hint") } else { t("scape.hint") };
        let line = pt.shape(hint, Size::Small, c.label_text);
        let (w, h) = (f32::from(line.width()), pt.line_height(Size::Small));
        let r = Rect::from_min_size(
            v2(area.right() - w - 3.0 * PAD - 8.0, area.bottom() - h - 2.0 * PAD - 8.0),
            v2(w + 2.0 * PAD, h + 2.0 * PAD),
        );
        if r.left() > panel_right + 8.0 {
            pt.rect(r, 4.0, c.label_bg);
            pt.line(&line, r.left() + PAD, r.center().y, Size::Small);
        }
    }

    /// The panel about the hovered item (else the focused one); returns its right edge.
    fn paint_item_panel(&self, vcx: &ViewRead<'_>, pt: &mut Painter, area: Rect, c: &ScapeColors) -> Option<f32> {
        let b = self.hover.hovered().or_else(|| vcx.core.sel().cursor().and_then(|i| self.block_of_item(vcx, i)))?;
        let mut lines: [String; 4] = Default::default();
        self.describe(vcx, b, &mut lines);
        let (title, _) = pt.name_line(self.name(vcx, self.stage.scene.blocks()[b as usize].owner), c.label_text, 420.0);
        let rows = lines.each_ref().map(|l| (!l.is_empty()).then(|| pt.shape(l, Size::Small, c.label_text)));
        let shown = rows.iter().flatten();
        let width = shown.clone().map(|l| f32::from(l.width())).fold(f32::from(title.width()), f32::max);
        let (body, small) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
        let height = body + small * shown.count() as f32 + 2.0 * PAD;
        let panel =
            Rect::from_min_size(v2(area.left() + 8.0, area.bottom() - height - 8.0), v2(width + 4.0 * PAD, height));
        pt.rect(panel, 4.0, c.label_bg);
        let x = panel.left() + 2.0 * PAD;
        let mut y = panel.top() + PAD + body / 2.0;
        pt.line(&title, x, y, Size::Body);
        y += body / 2.0 + small / 2.0;
        for row in rows.iter().flatten() {
            pt.line(row, x, y, Size::Small);
            y += small;
        }
        Some(panel.right())
    }

    /// Whether the item `owner` stands for is selected (or, found in the subfolders, picked).
    pub(in crate::list::scape) fn is_selected(&self, vcx: &ViewRead<'_>, owner: Owner) -> bool {
        match owner {
            Owner::Row(r) => vcx.core.sel().is_selected(vcx.core.shown().view()[r as usize]),
            Owner::Node(n) => self.picked.contains(&n),
            Owner::Root | Owner::Behind(_) => false,
        }
    }

    /// What the information panel says about block `b`: kind and size, a folder's total size, what is not shown,
    /// where it is.
    fn describe(&self, vcx: &ViewRead<'_>, b: u32, out: &mut [String; 4]) {
        let block = &self.stage.scene.blocks()[b as usize];
        let platform = self.stage.scene.group_of(b).filter(|g| g.first == b);
        let more = platform.map_or(0, |g| g.more);
        if let Some(g) = platform
            && let Some(size) = g.size
        {
            let mut text = String::new();
            format::size_human(size, &mut text);
            out[1] = if g.exact {
                filemar_i18n::tf!("scape.size_in_all", text)
            } else {
                filemar_i18n::tf!("scape.size_at_least", text)
            };
        }
        match block.owner {
            Owner::Root => {
                out[0] = filemar_i18n::tn!("common.items", vcx.core.shown().view().len(), vcx.core.shown().view().len())
            }
            Owner::Row(row) => {
                let it = vcx.core.listing().item(vcx.core.shown().view()[row as usize]);
                if it.is_dir() {
                    out[0] = t("list.folder").to_owned();
                } else {
                    format::size_human(it.size, &mut out[0]);
                }
            }
            Owner::Node(n) => {
                let Some(tree) = &self.survey.tree else { return };
                let node = &tree.nodes()[n as usize];
                match block.look {
                    Look::File(_) => format::size_human(node.size, &mut out[0]),
                    Look::Platform { read: true } => {
                        out[0] = filemar_i18n::tn!("common.items", node.entries as usize, node.entries)
                    }
                    Look::Platform { read: false } => out[0] = t("scape.not_read").to_owned(),
                }
                let path = tree.path(vcx.core.folder(), n);
                out[3] = path.to_string_lossy().into_owned();
            }
            Owner::Behind(i) => self.describe_behind(i, out),
        }
        if more > 0 {
            out[2] = filemar_i18n::tn!("scape.more_not_shown", more as usize, more);
        }
    }
}

/// A name on a rounded plate centered at `center` (with a border of `border`), shortened in the middle when it is
/// too wide.
pub(in crate::list::scape) fn label(
    pt: &mut Painter,
    name: &str,
    center: V2,
    text: Rgba,
    bg: Rgba,
    border: Option<Rgba>,
) {
    let (line, _) = pt.name_line(name, text, LABEL_MAX);
    let (w, h) = (f32::from(line.width()), pt.line_height(Size::Body));
    let rect = Rect::from_center_size(center, v2(w + 2.0 * PAD, h));
    pt.rect(rect, 3.0, bg);
    if let Some(border) = border {
        pt.stroke(rect, 3.0, 1.0, border);
    }
    pt.line(&line, rect.left() + PAD, rect.center().y, Size::Body);
}
