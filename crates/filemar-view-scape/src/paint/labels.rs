//! The landscape's texts: the labels of the near and the marked blocks, the information panel about the hovered or
//! focused item, and the controls' hint.

use super::Frame;
use crate::model::Projector;
use crate::model::{Behind, BlockId, KnownSize, Look, Owner, Seen};
use crate::screen::v2_of;
use crate::theme::{self as sm, ScapeColors};
use filemar_i18n::t;
use filemar_ui_base::format;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_view::view_cx::ViewRead;
use gpui::Rgba;

/// Labels wider than this are shortened in the middle.
const LABEL_MAX: f32 = 260.0;
const PAD: f32 = 4.0;

impl Frame<'_> {
    /// Labels of the nearest platforms and files (and always of the hovered, selected and focused items and of the
    /// folder the chosen road starts at), far ones first so near ones stay readable. The chosen road's subfolders
    /// have their names on the road instead.
    pub(super) fn paint_labels(
        &self,
        vcx: &ViewRead<'_>,
        pt: &mut Painter,
        pr: &Projector,
        visible: &[Seen<BlockId>],
        labels: &mut Vec<Seen<BlockId>>,
        c: &ScapeColors,
    ) {
        labels.clear();
        let mut files = 0;
        for &Seen { what: b, dist } in visible.iter().rev() {
            let block = &self.stage.scene[b];
            if block.is_platform() && self.on_road(b) {
                continue;
            }
            let marked = self.hover.is_hovered(b)
                || matches!(block.owner, Owner::Root | Owner::Behind(Behind::Parent))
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
                labels.push(Seen { what: b, dist });
            }
        }
        labels.sort_unstable_by(|a, b| b.dist.total_cmp(&a.dist));
        for &Seen { what: b, dist } in labels.iter() {
            let block = &self.stage.scene[b];
            let Some(anchor) = pr.point(block.label_anchor()).map(v2_of) else { continue };
            let marked = self.hover.is_hovered(b) || self.is_selected(vcx, block.owner);
            let text = if marked { c.accent } else { c.label_text };
            let alpha =
                if block.is_platform() { (1.0 - dist / sm::PLATFORM_LABEL_DISTANCE).clamp(0.4, 1.0) } else { 1.0 };
            // The anchor is the label's bottom middle.
            let center = v2(anchor.x, anchor.y - pt.line_height(Size::Body) / 2.0);
            label(pt, self.name(vcx, block.owner), center, text, faded(c.label_bg, alpha), None);
        }
    }

    /// The panel about the hovered item (else the focused one) at the bottom left, and the controls at the bottom
    /// right. The FSN view shows everything about its items by their shapes and colors and has no panel.
    pub(super) fn paint_info(&self, vcx: &ViewRead<'_>, pt: &mut Painter, area: Rect, c: &ScapeColors) {
        let panel = if self.mode.has_info_panel() { self.paint_item_panel(vcx, pt, area, c) } else { None };
        let panel_right = panel.unwrap_or(area.left() + 300.0);
        let hint = t(self.mode.hint());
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
        let b = self
            .hover
            .hovered()
            .or_else(|| vcx.core.sel().cursor().and_then(|i| self.stage.block_of_item(self.key, i)))?;
        let info = self.describe(vcx, b);
        let (title, _) = pt.name_line(self.name(vcx, self.stage.scene[b].owner), c.label_text, 420.0);
        let rows = info.lines().map(|l| l.map(|l| pt.shape(l, Size::Small, c.label_text)));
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

    /// What the information panel says about block `b`.
    fn describe(&self, vcx: &ViewRead<'_>, b: BlockId) -> InfoPanel {
        let block = &self.stage.scene[b];
        let platform = self.stage.scene.group_at(b);
        let human = |bytes: u64| {
            let mut text = String::new();
            format::size_human(bytes, &mut text);
            text
        };
        let total = match platform.map_or(KnownSize::Unknown, |g| g.size) {
            KnownSize::Exact(bytes) => Some(filemar_i18n::tf!("scape.size_in_all", human(bytes))),
            KnownSize::AtLeast(bytes) => Some(filemar_i18n::tf!("scape.size_at_least", human(bytes))),
            KnownSize::Unknown => None,
        };
        let more = platform.map_or(0, |g| g.more);
        let hidden = (more > 0).then(|| filemar_i18n::tn!("scape.more_not_shown", more as usize, more));
        let (kind, path) = match block.owner {
            Owner::Root => {
                let shown = vcx.core.shown().view().len();
                (Some(filemar_i18n::tn!("common.items", shown, shown)), None)
            }
            Owner::Row(row) => {
                let it = vcx.core.listing().item(vcx.core.shown().view()[row]);
                (Some(if it.is_dir() { t("list.folder").to_owned() } else { human(it.size) }), None)
            }
            Owner::Node(n) => match &self.survey.tree {
                Some(tree) => {
                    let node = &tree[n];
                    let kind = match block.look {
                        Look::File(_) => human(node.size),
                        Look::Platform { read: true } => {
                            let entries = node.contents().map_or(0, |c| c.entries);
                            filemar_i18n::tn!("common.items", entries as usize, entries)
                        }
                        Look::Platform { read: false } => t("scape.not_read").to_owned(),
                    };
                    (Some(kind), Some(tree.path(vcx.core.folder(), n)))
                }
                None => (None, None),
            },
            Owner::Behind(entry) => self.survey.describe_behind(entry).unzip(),
        };
        InfoPanel { kind, total, hidden, path: path.map(|p| p.to_string_lossy().into_owned()) }
    }
}

/// What the information panel says about an item below its name; a line it has nothing to say for is left out.
struct InfoPanel {
    /// What it is: a file's size, a folder, a folder's number of items.
    kind: Option<String>,
    /// A folder's size with everything below it.
    total: Option<String>,
    /// How many of a folder's entries are not shown.
    hidden: Option<String>,
    /// Where it is, for what the list does not show itself.
    path: Option<String>,
}

impl InfoPanel {
    /// The lines from top to bottom.
    fn lines(&self) -> [Option<&str>; 4] {
        [&self.kind, &self.total, &self.hidden, &self.path].map(|l| l.as_deref())
    }
}

/// A name on a rounded plate centered at `center` (with a border of `border`), shortened in the middle when it is
/// too wide.
pub(crate) fn label(pt: &mut Painter, name: &str, center: V2, text: Rgba, bg: Rgba, border: Option<Rgba>) {
    let (line, _) = pt.name_line(name, text, LABEL_MAX);
    let (w, h) = (f32::from(line.width()), pt.line_height(Size::Body));
    let rect = Rect::from_center_size(center, v2(w + 2.0 * PAD, h));
    pt.rect(rect, 3.0, bg);
    if let Some(border) = border {
        pt.stroke(rect, 3.0, 1.0, border);
    }
    pt.line(&line, rect.left() + PAD, rect.center().y, Size::Body);
}
