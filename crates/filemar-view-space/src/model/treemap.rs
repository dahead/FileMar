//! The treemap layout: the focus folder fills the area, its children share it as squarified rectangles whose areas
//! are their sizes (`usage::squarify`), and every folder is divided the same way inside a frame with a name
//! strip at its top, down to a level limit or until a folder gets too small. Children too small to see are left out
//! (their folder's ground shows through); an empty folder's children share it equally.

use filemar_fs::usage::{Rect, UsageId, UsageTree, squarify};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cell {
    pub node: UsageId,
    pub rect: Rect,
    /// Levels below the focus (the focus: 0).
    pub depth: u16,
    /// A folder whose children are laid out inside it: it has a name strip of [`Frame::strip`] at its top.
    pub opened: bool,
}

/// How deep and how fine to lay out.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    /// Levels of folders opened below the focus (the focus itself is level 0).
    pub levels: u16,
    /// Height of a folder's name strip, and the frame around its children.
    pub strip: f32,
    pub pad: f32,
    /// The least width and height of a folder that is opened.
    pub open_min: f32,
    /// The least area (square pixels) of a child that is laid out.
    pub area_min: f32,
}

/// Lays out `focus` of `tree` into `area`, replacing `out` (a folder before its children).
pub(crate) fn layout(tree: &UsageTree, focus: UsageId, area: Rect, frame: Frame, out: &mut Vec<Cell>) {
    out.clear();
    if tree.nodes.is_empty() || area.width <= 0.0 || area.height <= 0.0 {
        return;
    }
    let (mut sizes, mut rects, mut kids) = (Vec::new(), Vec::new(), Vec::new());
    let mut stack = vec![(focus, area, 0u16)];
    while let Some((node, rect, depth)) = stack.pop() {
        let n = &tree[node];
        let Rect { x, y, width: w, height: h } = rect;
        let opens = n.kind.is_folder()
            && depth < frame.levels
            && w >= frame.open_min
            && h >= frame.open_min + frame.strip
            && !n.children.is_empty();
        out.push(Cell { node, rect, depth, opened: opens });
        if !opens {
            continue;
        }
        let inner = Rect {
            x: x + frame.pad,
            y: y + frame.strip,
            width: w - 2.0 * frame.pad,
            height: h - frame.strip - frame.pad,
        };
        if inner.width <= 0.0 || inner.height <= 0.0 {
            continue;
        }
        // An empty folder's children (all of zero bytes) share it equally, so its items still show.
        let empty = n.size == 0;
        kids.clear();
        kids.extend(n.children.iter().copied().filter(|&c| empty || tree[c].size > 0));
        sizes.clear();
        sizes.extend(kids.iter().map(|&c| if empty { 1 } else { tree[c].size }));
        squarify(&sizes, inner, &mut rects);
        // Reversed, so the stack hands out the largest child first.
        for (&c, r) in kids.iter().zip(&rects).rev() {
            if r.width * r.height >= frame.area_min && r.width >= 1.0 && r.height >= 1.0 {
                stack.push((c, *r, depth + 1));
            }
        }
    }
}
