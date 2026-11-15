//! What the canvas shows: the treemap of a folder three levels deep below a header (the folder, its totals and
//! "Rescan"), the progress of a scan, or a message. Every cell of a file or folder is that item to filemar (a click
//! selects it, a double click opens it – a folder then shows in the map –, the context menu is the item's) and
//! tells its path and size as its tooltip. A folder's children share its base color from the folder color palette,
//! deeper levels are lighter.

use crate::squarify::{Rect, squarify};
use crate::text::Texts;
use crate::tree::{Kind, Tree};
use filemar_plugin_api::Color;
use filemar_plugin_api::canvas::{
    DisplayList, Hit, Paint, Point, Rect as CanvasRect, Rectangle, Text, TextAlign, ThemeColor,
};

/// Hit id of the header's link "Rescan".
pub const RESCAN: u64 = 1;
/// Hit id of the header's link "Cancel" while scanning.
pub const CANCEL: u64 = 2;
/// Hit ids of cells: this plus the node.
const CELL_IDS: u64 = 16;
/// Levels drawn below the shown folder.
const DEPTH: u32 = 3;
/// Height of a folder's name strip inside the map.
const LABEL: f32 = 16.0;
const HEADER: f32 = 52.0;
const MARGIN: f32 = 8.0;
const SMALL: f32 = 11.0;
/// Cells smaller than this (either side) are not drawn.
const CELL_MIN: f32 = 3.0;
/// Cells drawn at most (each takes up to three elements; filemar paints 20,000).
const CELLS_MAX: usize = 6000;
/// About the width of a character in the size of the font (the canvas cannot measure texts).
const CHAR_WIDTH: f32 = 0.5;
/// Base colors: filemar's folder color palette.
const PALETTE: [u32; 9] = [0xE74856, 0xF7630C, 0xFFB900, 0x16C60C, 0x00B7C3, 0x0078D4, 0x8764B8, 0xE3008C, 0x7A7574];
/// The content backgrounds the cells are mixed with, for light and dark themes.
const BACKGROUND: (u32, u32) = (0xFFFFFF, 0x202020);

/// The map of the folder `node` of `tree` on a canvas of `size`.
pub fn map(tree: &Tree, node: u32, size: (f32, f32), t: &Texts) -> DisplayList {
    let mut list = DisplayList::default();
    let n = &tree.nodes[node as usize];
    let line = format!("{} · {}", t.size_in_files(n.size, n.files), scanned(tree, node, t));
    let link = (RESCAN, t.text("Rescan", &[]), t.text("Scan the folder again", &[]));
    header(&mut list, &tree.path(node).to_string_lossy(), &line, Some(link), size.0);
    let area = [MARGIN, HEADER, size.0 - 2.0 * MARGIN, size.1 - HEADER - MARGIN];
    if area[2] < 8.0 || area[3] < 8.0 {
        return list;
    }
    let back = Rectangle { rect: rect(area), radius: 4.0, fill: ThemeColor::Divider.into(), ..Rectangle::default() };
    list.push(back);
    if n.size == 0 {
        center(&mut list, area, &t.text("Nothing in this folder takes space", &[]));
        return list;
    }
    let inner = [area[0] + 2.0, area[1] + 2.0, area[2] - 4.0, area[3] - 4.0];
    let mut painter = Painter { tree, t, list: &mut list, cells: 0, scratch: Vec::new() };
    painter.node(node, inner, 0, None);
    list
}

/// "1,234 folders" for the tree's root, else which scan the folder comes from.
fn scanned(tree: &Tree, node: u32, t: &Texts) -> String {
    if node == 0 {
        t.count(tree.folders, "1 folder", "{} folders", &[])
    } else {
        t.text("From the scan of {}", &[&tree.root.to_string_lossy()])
    }
}

/// A scan of `folder` in progress: its totals so far.
pub fn progress(folder: &str, (bytes, files): (u64, u64), size: (f32, f32), t: &Texts) -> DisplayList {
    let mut list = DisplayList::default();
    let link = (CANCEL, t.text("Cancel", &[]), t.text("Stop scanning", &[]));
    header(&mut list, folder, &t.text("Scanning …", &[]), Some(link), size.0);
    let area = [MARGIN, HEADER, size.0 - 2.0 * MARGIN, size.1 - HEADER - MARGIN];
    center(&mut list, area, &t.text("Scanning … {}", &[&t.size_in_files(bytes, files)]));
    list
}

/// `text` below a header of `folder`, with an optional link (hit id, label, tooltip) in the header.
pub fn message(folder: &str, text: &str, link: Option<(u64, String, String)>, size: (f32, f32)) -> DisplayList {
    let mut list = DisplayList::default();
    header(&mut list, folder, "", link, size.0);
    let area = [MARGIN, HEADER, size.0 - 2.0 * MARGIN, size.1 - HEADER - MARGIN];
    center(&mut list, area, text);
    list
}

fn rect(r: Rect) -> CanvasRect {
    CanvasRect::new(r[0], r[1], r[2], r[3])
}

/// The folder in the first line, `line` below it, a link at the right end of the first line.
fn header(list: &mut DisplayList, title: &str, line: &str, link: Option<(u64, String, String)>, width: f32) {
    let mut room = width - 2.0 * MARGIN;
    if let Some((id, label, tooltip)) = link {
        let w = text_width(&label, 13.0) + 8.0;
        room -= w + 12.0;
        let area = CanvasRect::new(width - MARGIN - w, 4.0, w, 22.0);
        list.push_hit(Rectangle { rect: area, ..Rectangle::default() }, Hit { id, tooltip, ..Hit::default() });
        let at = Point { x: width - MARGIN - 4.0, y: 8.0 };
        list.push(Text {
            at,
            text: label,
            align: TextAlign::Right,
            color: ThemeColor::Accent.into(),
            ..Text::default()
        });
    }
    list.clip(CanvasRect::new(MARGIN, 4.0, room.max(0.0), 44.0), |list| {
        list.push(Text { at: Point { x: MARGIN, y: 8.0 }, text: title.to_owned(), ..Text::default() });
        let secondary = ThemeColor::TextSecondary.into();
        let at = Point { x: MARGIN, y: 29.0 };
        list.push(Text { at, text: line.to_owned(), font_size: 12.0, color: secondary, ..Text::default() });
    });
}

fn center(list: &mut DisplayList, area: Rect, text: &str) {
    let at = Point { x: area[0] + area[2] / 2.0, y: area[1] + area[3] / 2.0 - 8.0 };
    list.push(Text { at, text: text.to_owned(), color: ThemeColor::TextSecondary.into(), ..Text::centered() });
}

/// About how wide `text` is at `font_size` (the canvas cannot measure).
fn text_width(text: &str, font_size: f32) -> f32 {
    text.chars().count() as f32 * font_size * CHAR_WIDTH
}

/// `text` cut with "…" to about `width` at `font_size`.
fn fit(text: String, width: f32, font_size: f32) -> String {
    let chars = (width / (font_size * CHAR_WIDTH)).max(0.0) as usize;
    if text.chars().count() <= chars {
        return text;
    }
    let mut out: String = text.chars().take(chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// `base` mixed with the content background by `amount` (0: `base`, 1: the background), per theme.
fn tint(base: u32, amount: f32) -> Paint {
    let mix = |b: u32| {
        let channel = |shift: u32| {
            let (x, y) = ((base >> shift & 0xFF) as f32, (b >> shift & 0xFF) as f32);
            ((x + (y - x) * amount).round() as u32) << shift
        };
        channel(16) | channel(8) | channel(0)
    };
    Color::themed(mix(BACKGROUND.0), mix(BACKGROUND.1)).into()
}

/// Lays out and draws the cells of a folder and, where they have room, of their folders.
struct Painter<'a> {
    tree: &'a Tree,
    t: &'a Texts,
    list: &'a mut DisplayList,
    cells: usize,
    /// Sizes and rectangles per depth, reused.
    scratch: Vec<(Vec<u64>, Vec<Rect>)>,
}

impl Painter<'_> {
    fn node(&mut self, index: u32, area: Rect, depth: u32, base: Option<u32>) {
        let tree = self.tree;
        let children = &tree.nodes[index as usize].children;
        if children.is_empty() || area[2] < 2.0 || area[3] < 2.0 {
            return;
        }
        let at = depth as usize;
        if self.scratch.len() <= at {
            self.scratch.resize_with(at + 1, Default::default);
        }
        let (mut sizes, mut rects) = std::mem::take(&mut self.scratch[at]);
        sizes.clear();
        sizes.extend(children.iter().map(|&c| tree.nodes[c as usize].size));
        squarify(&sizes, area, &mut rects);
        for (k, (&child, &r)) in children.iter().zip(rects.iter()).enumerate() {
            if self.cells >= CELLS_MAX {
                break;
            }
            if r[2] < CELL_MIN || r[3] < CELL_MIN {
                continue;
            }
            self.cells += 1;
            let base = base.unwrap_or(PALETTE[k % PALETTE.len()]);
            let n = &tree.nodes[child as usize];
            let nested = n.kind == Kind::Folder && depth + 1 < DEPTH && r[2] > 40.0 && r[3] > LABEL + 24.0;
            self.cell(child, r, base, depth, nested);
            if nested {
                let inner = [r[0] + 2.0, r[1] + LABEL + 1.0, r[2] - 4.0, r[3] - LABEL - 3.0];
                self.node(child, inner, depth + 1, Some(base));
            }
        }
        self.scratch[at] = (sizes, rects);
    }

    /// One cell with its hit area and, where it has room, its label (at the top of a nested folder, else centered).
    fn cell(&mut self, index: u32, r: Rect, base: u32, depth: u32, nested: bool) {
        let (tree, t) = (self.tree, self.t);
        let n = &tree.nodes[index as usize];
        let fill = match n.kind {
            Kind::SmallerFiles => Color::themed(0xDADADA, 0x3C3C3C).into(),
            Kind::File => tint(base, 0.35),
            Kind::Folder => tint(base, 0.55 - 0.12 * depth as f32),
        };
        let size = t.size(n.size);
        let name = match n.kind {
            Kind::SmallerFiles => t.count(n.files, "1 smaller file", "{} smaller files", &[]),
            _ => n.name.to_string(),
        };
        let (target, tooltip) = match n.kind {
            Kind::SmallerFiles => (String::new(), format!("{name}\n{size}")),
            Kind::File => (tree.path(index).to_string_lossy().into_owned(), format!("{name}\n{size}")),
            Kind::Folder => {
                let path = tree.path(index).to_string_lossy().into_owned();
                let tooltip = format!("{path}\n{}", t.size_in_files(n.size, n.files));
                (path, tooltip)
            }
        };
        let cell =
            Rectangle { rect: rect(r), radius: 2.0, fill, border: ThemeColor::Divider.into(), border_width: 1.0 };
        self.list.push_hit(cell, Hit { id: CELL_IDS + u64::from(index), target, tooltip });
        let label = if nested || (r[2] > 48.0 && r[3] > LABEL + 2.0) { format!("{name}  {size}") } else { return };
        let text = fit(label, r[2] - 8.0, SMALL);
        let element = if nested {
            Text { at: Point { x: r[0] + 4.0, y: r[1] + 1.0 }, text, font_size: SMALL, ..Text::default() }
        } else {
            let at = Point { x: r[0] + r[2] / 2.0, y: r[1] + r[3] / 2.0 - 7.0 };
            Text { at, text, font_size: SMALL, ..Text::centered() }
        };
        self.list.clip(rect(r), |list| list.push(element));
    }
}
