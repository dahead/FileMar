//! The icicle layout: one row per level below a base node, every node as wide as its size (a flame graph upside
//! down). The horizontal window (a part of the root's size, as shares) is mapped onto the width, so zooming into a
//! folder or along a row only changes the window. Children narrower than the least width are not laid out one by
//! one: as they come largest first, the first too narrow one and all after it become one tail bar ([`super::NONE`])
//! at the end of their parent. Only bars that reach into the width are laid out.

use super::tree::{NONE, Spans};
use filemar_fs::usage::{UsageId, UsageTree};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bar {
    /// The node, or [`NONE`] for the tail of the smallest children of `parent`.
    pub node: UsageId,
    /// The folder `node` is in ([`NONE`] for the root).
    pub parent: UsageId,
    /// Rows below the base node (the base: 0).
    pub level: u16,
    /// Left and right edge (pixels from the left of the width; may lie outside it).
    pub x0: f32,
    pub x1: f32,
    /// For a tail: where its children start in `parent`'s children (they run to the end); else 0.
    pub tail: u32,
}

/// What to lay out: the rows below `base`, the part `window` of the root's size (shares) mapped onto `width`
/// pixels, and the least width of a bar.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    pub base: UsageId,
    pub levels: u16,
    pub window: (f64, f64),
    pub width: f32,
    pub min: f32,
}

/// Lays out the bars of `frame` into `out` (replaced), a parent before its children.
pub(crate) fn layout(tree: &UsageTree, spans: &Spans, frame: Frame, out: &mut Vec<Bar>) {
    out.clear();
    if tree.nodes.is_empty() || frame.levels == 0 || frame.width <= 0.0 {
        return;
    }
    let (va, vb) = frame.window;
    let scale = f64::from(frame.width) / (vb - va).max(f64::MIN_POSITIVE);
    let x = |t: f64| ((t - va) * scale) as f32;
    let mut stack = vec![(frame.base, 0u16)];
    while let Some((node, level)) = stack.pop() {
        let (x0, x1) = (x(spans.start[node.index()]), x(spans.end(node)));
        out.push(Bar { node, parent: tree[node].parent.unwrap_or(NONE), level, x0, x1, tail: 0 });
        if level + 1 >= frame.levels {
            continue;
        }
        // Pushed in reverse below, so the stack hands out the largest child first.
        let first = stack.len();
        for (k, &c) in tree[node].children.iter().enumerate() {
            let (c0, c1) = (x(spans.start[c.index()]), x(spans.end(c)));
            if c0 > frame.width {
                break;
            }
            if c1 - c0 < frame.min {
                if x1.min(frame.width) - c0.max(0.0) >= frame.min {
                    out.push(Bar { node: NONE, parent: node, level: level + 1, x0: c0, x1, tail: k as u32 });
                }
                break;
            }
            if c1 >= 0.0 {
                stack.push((c, level + 1));
            }
        }
        stack[first..].reverse();
    }
}

/// The window that shows `node` whole.
pub(crate) fn window_of(spans: &Spans, node: UsageId) -> (f64, f64) {
    let start = spans.start[node.index()];
    (start, start + spans.share[node.index()].max(f64::MIN_POSITIVE))
}
