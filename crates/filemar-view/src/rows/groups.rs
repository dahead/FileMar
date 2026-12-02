//! The group heads of the details view ("Group by"): the group's text and its count, with a line to the right
//! (Explorer).

use super::{Frame, RowsCx};
use crate::layout::GROUP_HEAD;
use crate::paint::IconCtx;
use filemar_fs::listing::GroupLabel;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::metrics as m;
use std::fmt::Write as _;

/// Paints the visible group heads as wide as the header's columns.
pub(super) fn paint_heads(rcx: &mut RowsCx<'_, '_>, painter: &mut Painter, frame: &Frame, ic: &mut IconCtx) {
    let heads = rcx.groups.map_or(&[][..], |g| g.heads);
    if heads.is_empty() {
        return;
    }
    let (core, p, width) = (&*rcx.vcx.core, ic.palette, rcx.header.total_width());
    let mut text = String::new();
    for (g, head) in heads.iter().enumerate() {
        let top = frame.layout.group_top(g);
        let rect = frame.screen_rect(Rect::from_min_size(v2(m::LIST_MARGIN, top), v2(width, GROUP_HEAD)));
        if rect.bottom() < frame.clip.top() {
            continue;
        }
        if rect.top() > frame.clip.bottom() {
            break;
        }
        text.clear();
        rcx.facts.group_label(core, head.label, &mut *ic.icons, &mut text);
        if !matches!(head.label, GroupLabel::Duplicate(_)) {
            let _ = write!(text, " ({})", head.rows);
        }
        let y = rect.bottom() - 12.0;
        let x = rect.left() + m::CELL_PAD;
        let end = x + painter.text(v2(x, y), Align::Left, &text, Size::Body, p.accent);
        let line = Rect::from_min_max(v2(end + 8.0, y), v2(rect.right() - m::CELL_PAD, y + 1.0));
        if line.is_positive() {
            painter.rect(line, 0.0, p.divider);
        }
    }
}
