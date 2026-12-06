//! The disk usage treemap: squarified layout of the zoomed folder, three levels deep, into a reused list of cells
//! (`layout`), painting them with quads and truncated labels (`paint`) and hit tests for hover and click (`hit`).
//! A folder's children share its base color from the folder color palette, deeper levels are lighter.

use filemar_core::folder_colors::PaletteColor;
use filemar_fs::usage::{self, NodeKind, UsageId, UsageTree};
use filemar_i18n::tf;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::format;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    App, Bounds, Hsla, Pixels, Point, Rgba, SharedString, TextAlign, TextRun, TruncateFrom, Window, fill, outline,
    point, px, size,
};

/// Levels drawn below the zoomed folder.
const DEPTH: u32 = 3;
/// Height of a folder's name strip inside the map.
const LABEL: f32 = 16.0;

/// The map's layout of the last frame: its bounds and the cells (for hit tests between frames).
#[derive(Default)]
pub(super) struct MapLayout {
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) cells: Vec<Cell>,
    /// Layout scratch per depth: sizes and rectangles (no allocation per frame once grown).
    pub(crate) scratch: Vec<(Vec<u64>, Vec<usage::Rect>)>,
}

/// Where a cell's label goes.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum LabelAt {
    None,
    /// Folder name strip at the top left.
    Top,
    Center,
}

pub(super) struct Cell {
    /// Window coordinates.
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) fill: Rgba,
    pub(crate) node: UsageId,
    pub(crate) label: LabelAt,
}

/// Lays out `current` of `tree` into `l.bounds`, replacing `l.cells`.
pub(super) fn layout(tree: &UsageTree, current: UsageId, l: &mut MapLayout, p: &Palette) {
    l.cells.clear();
    let b = l.bounds;
    let area = usage::Rect {
        x: f32::from(b.origin.x) + 2.0,
        y: f32::from(b.origin.y) + 2.0,
        width: f32::from(b.size.width) - 4.0,
        height: f32::from(b.size.height) - 4.0,
    };
    let MapLayout { cells, scratch, .. } = l;
    node(tree, current, area, 0, None, p, cells, scratch);
}

#[allow(
    clippy::too_many_arguments,
    reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
)]
fn node(
    tree: &UsageTree,
    index: UsageId,
    area: usage::Rect,
    depth: u32,
    base: Option<Rgba>,
    p: &Palette,
    cells: &mut Vec<Cell>,
    scratch: &mut Vec<(Vec<u64>, Vec<usage::Rect>)>,
) {
    let children = &tree[index].children;
    if children.is_empty() || area.width < 2.0 || area.height < 2.0 {
        return;
    }
    if scratch.len() <= depth as usize {
        scratch.resize_with(depth as usize + 1, Default::default);
    }
    let (mut sizes, mut rects) = std::mem::take(&mut scratch[depth as usize]);
    sizes.clear();
    sizes.extend(children.iter().map(|&c| tree[c].size));
    usage::squarify(&sizes, area, &mut rects);
    for (k, (&child, r)) in children.iter().zip(rects.iter()).enumerate() {
        if r.width < 1.0 || r.height < 1.0 {
            continue;
        }
        let base = base.unwrap_or_else(|| PaletteColor::cycled(k).rgb().to_rgba());
        let n = &tree[child];
        let fill = match n.kind {
            NodeKind::SmallerFiles => mix(p.layer, p.text, 0.18),
            NodeKind::File(_) => mix(base, p.content, 0.35),
            NodeKind::Root | NodeKind::Folder(_) => mix(base, p.content, 0.55 - 0.12 * depth as f32),
        };
        let bounds = Bounds::new(point(px(r.x), px(r.y)), size(px(r.width), px(r.height)));
        let nested = n.kind.is_folder() && depth + 1 < DEPTH && r.width > 40.0 && r.height > LABEL + 24.0;
        let label = if nested {
            LabelAt::Top
        } else if r.width > 48.0 && r.height > LABEL + 2.0 {
            LabelAt::Center
        } else {
            LabelAt::None
        };
        cells.push(Cell { bounds, fill, node: child, label });
        if nested {
            let inner = usage::Rect {
                x: r.x + 2.0,
                y: r.y + LABEL + 1.0,
                width: r.width - 4.0,
                height: r.height - LABEL - 3.0,
            };
            node(tree, child, inner, depth + 1, Some(base), p, cells, scratch);
        }
    }
    scratch[depth as usize] = (sizes, rects);
}

/// What the pointer is over in the map.
#[derive(Clone, Copy)]
pub(super) struct Hit {
    /// The deepest cell's node.
    pub(super) node: UsageId,
    /// The folder a click zooms into: the deepest folder on the way (none over a file at the top level).
    pub(super) folder: Option<UsageId>,
}

/// What `pointer` is over.
pub(super) fn hit(l: &MapLayout, tree: &UsageTree, pointer: Option<Point<Pixels>>) -> Option<Hit> {
    let pointer = pointer?;
    let mut found: Option<Hit> = None;
    // Cells are stored parent before children: the last match is the deepest.
    for cell in l.cells.iter().filter(|c| c.bounds.contains(&pointer)) {
        let folder = tree[cell.node].kind.is_folder().then_some(cell.node).or(found.and_then(|h| h.folder));
        found = Some(Hit { node: cell.node, folder });
    }
    found
}

#[allow(
    clippy::too_many_arguments,
    reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
)]
pub(super) fn paint(
    l: &MapLayout,
    tree: &UsageTree,
    pointer: Option<Point<Pixels>>,
    font: gpui::Font,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) {
    let border: Hsla = p.layer.into();
    let font_size = px(m::FONT_SMALL);
    let mut wrapper = window.text_system().line_wrapper(font.clone(), font_size);
    let line_height = window.line_height();
    let (mut text, mut size_text) = (String::new(), String::new());
    for cell in &l.cells {
        let hovered = pointer.is_some_and(|pt| cell.bounds.contains(&pt));
        let fill_color = if hovered && !tree[cell.node].kind.is_folder() {
            mix(cell.fill, gpui::white().into(), 0.15)
        } else {
            cell.fill
        };
        window.paint_quad(fill(cell.bounds, fill_color).corner_radii(px(2.0)));
        window.paint_quad(outline(cell.bounds, border, gpui::BorderStyle::Solid).corner_radii(px(2.0)));
        if cell.label == LabelAt::None {
            continue;
        }
        let max_width = f32::from(cell.bounds.size.width) - 8.0;
        text.clear();
        let n = &tree[cell.node];
        match &n.kind {
            NodeKind::SmallerFiles => text.push_str(&tf!("disk.smaller_files", n.files)),
            NodeKind::Folder(name) | NodeKind::File(name) => text.push_str(name.as_str()),
            NodeKind::Root => text.push_str(&tree.root.to_string_lossy()),
        }
        text.push_str("  ");
        // `size_human` clears its buffer: it writes into its own.
        format::size_human(n.size, &mut size_text);
        text.push_str(&size_text);
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color: p.text.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = [run];
        let (shown, runs) = wrapper.truncate_line(
            SharedString::from(text.clone()),
            px(max_width.max(8.0)),
            "…",
            &runs,
            TruncateFrom::End,
        );
        let line = window.text_system().shape_line(shown, font_size, &runs, None);
        let origin = match cell.label {
            LabelAt::Top => point(cell.bounds.origin.x + px(4.0), cell.bounds.origin.y + px(1.0)),
            _ => {
                let c = cell.bounds.center();
                point(c.x - line.width / 2.0, c.y - line_height / 2.0)
            }
        };
        let _ = line.paint(origin, line_height, TextAlign::Left, None, window, cx);
    }
}
