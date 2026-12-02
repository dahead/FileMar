//! The disk usage treemap: squarified layout of the zoomed folder, three levels deep, into a reused list of cells
//! (`layout`), painting them with quads and truncated labels (`paint`) and hit tests for hover and click (`hit`).
//! A folder's children share its base color from the folder color palette, deeper levels are lighter.

use filemar_core::folder_colors::PALETTE;
use filemar_fs::usage::{self, NodeKind, UsageTree};
use filemar_i18n::tf;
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
    pub(crate) node: u32,
    pub(crate) kind: NodeKind,
    pub(crate) label: LabelAt,
}

/// Lays out `current` of `tree` into `l.bounds`, replacing `l.cells`.
pub(super) fn layout(tree: &UsageTree, current: u32, l: &mut MapLayout, p: &Palette) {
    l.cells.clear();
    let b = l.bounds;
    let area = [
        f32::from(b.origin.x) + 2.0,
        f32::from(b.origin.y) + 2.0,
        f32::from(b.size.width) - 4.0,
        f32::from(b.size.height) - 4.0,
    ];
    let MapLayout { cells, scratch, .. } = l;
    node(tree, current, area, 0, None, p, cells, scratch);
}

#[allow(
    clippy::too_many_arguments,
    reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
)]
fn node(
    tree: &UsageTree,
    index: u32,
    area: [f32; 4],
    depth: u32,
    base: Option<Rgba>,
    p: &Palette,
    cells: &mut Vec<Cell>,
    scratch: &mut Vec<(Vec<u64>, Vec<usage::Rect>)>,
) {
    let children = &tree.nodes[index as usize].children;
    if children.is_empty() || area[2] < 2.0 || area[3] < 2.0 {
        return;
    }
    if scratch.len() <= depth as usize {
        scratch.resize_with(depth as usize + 1, Default::default);
    }
    let (mut sizes, mut rects) = std::mem::take(&mut scratch[depth as usize]);
    sizes.clear();
    sizes.extend(children.iter().map(|&c| tree.nodes[c as usize].size));
    usage::squarify(&sizes, area, &mut rects);
    for (k, (&child, r)) in children.iter().zip(rects.iter()).enumerate() {
        if r[2] < 1.0 || r[3] < 1.0 {
            continue;
        }
        let base = base.unwrap_or_else(|| {
            let (_, c) = PALETTE[k % PALETTE.len()];
            filemar_ui_base::theme::rgb(c)
        });
        let n = &tree.nodes[child as usize];
        let fill = match n.kind {
            NodeKind::SmallerFiles => mix(p.layer, p.text, 0.18),
            NodeKind::File => mix(base, p.content, 0.35),
            NodeKind::Folder => mix(base, p.content, 0.55 - 0.12 * depth as f32),
        };
        let bounds = Bounds::new(point(px(r[0]), px(r[1])), size(px(r[2]), px(r[3])));
        let nested = n.kind == NodeKind::Folder && depth + 1 < DEPTH && r[2] > 40.0 && r[3] > LABEL + 24.0;
        let label = if nested {
            LabelAt::Top
        } else if r[2] > 48.0 && r[3] > LABEL + 2.0 {
            LabelAt::Center
        } else {
            LabelAt::None
        };
        cells.push(Cell { bounds, fill, node: child, kind: n.kind, label });
        if nested {
            let inner = [r[0] + 2.0, r[1] + LABEL + 1.0, r[2] - 4.0, r[3] - LABEL - 3.0];
            node(tree, child, inner, depth + 1, Some(base), p, cells, scratch);
        }
    }
    scratch[depth as usize] = (sizes, rects);
}

/// The deepest cell under `pointer` and the folder a click there zooms into (the deepest folder on the way).
pub(super) fn hit(l: &MapLayout, pointer: Option<Point<Pixels>>) -> Option<(u32, Option<u32>)> {
    let pointer = pointer?;
    let mut found: Option<(u32, Option<u32>)> = None;
    // Cells are stored parent before children: the last match is the deepest.
    for cell in l.cells.iter().filter(|c| c.bounds.contains(&pointer)) {
        let zoom = (cell.kind == NodeKind::Folder).then_some(cell.node).or(found.and_then(|(_, z)| z));
        found = Some((cell.node, zoom));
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
        let fill_color = if hovered && cell.kind != NodeKind::Folder {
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
        let n = &tree.nodes[cell.node as usize];
        match n.kind {
            NodeKind::SmallerFiles => text.push_str(&tf!("disk.smaller_files", n.files)),
            _ => text.push_str(&n.name),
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
