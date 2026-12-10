//! The groups' heads ("Group by"), the same in every view the rows component paints: the group's text (in the tag's
//! color behind its dot for a tag's group), its item count small and gray, a line, and at the right the icons of
//! what a click does with the group ([`GroupAction`]). [`GroupHead`] is one head on screen: it paints itself and
//! answers which action is under the pointer.

use super::{Frame, RowsCx};
use crate::core::ListCore;
use crate::layout::GroupIx;
use crate::paint::IconCtx;
use filemar_fs::listing::GroupLabel;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::Rgba;
use std::fmt::Write as _;

/// Side of an action's button in a head.
const BUTTON: f32 = 22.0;
/// Side of the box an action's icon is drawn in.
const ICON: f32 = 14.0;
/// Space between the parts of a head.
const GAP: f32 = 8.0;
/// From the head's bottom up to the middle of its text, line and buttons.
const MIDDLE: f32 = 13.0;

/// What a click in a group's head does with the group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupAction {
    /// Selects every item of the group.
    SelectAll,
}

/// An action of a group's head under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupHit {
    pub group: GroupIx,
    pub action: GroupAction,
}

/// What a head says about its group.
struct HeadText<'a> {
    label: &'a str,
    /// The group's item count (`None`: the label says it).
    count: Option<u32>,
    /// The color of the tag the group is of.
    tag: Option<Rgba>,
}

/// A group's head on screen.
pub struct GroupHead {
    rect: Rect,
}

impl GroupHead {
    /// The head that fills `rect` (window coordinates).
    pub fn new(rect: Rect) -> GroupHead {
        GroupHead { rect }
    }

    fn middle(&self) -> f32 {
        self.rect.bottom() - MIDDLE
    }

    /// The button of `action`.
    fn button(&self, action: GroupAction) -> Rect {
        let from_right = match action {
            GroupAction::SelectAll => 0.0,
        };
        let x = self.rect.right() - m::CELL_PAD - BUTTON / 2.0 - from_right * BUTTON;
        Rect::from_center_size(v2(x, self.middle()), v2(BUTTON, BUTTON))
    }

    /// The action whose button is at `p`.
    pub fn action_at(&self, p: V2) -> Option<GroupAction> {
        [GroupAction::SelectAll].into_iter().find(|&action| self.button(action).contains(p))
    }

    /// Paints the head; `hovered` is the action under the pointer.
    fn paint(&self, painter: &mut Painter, text: &HeadText<'_>, hovered: Option<GroupAction>, p: &Palette) {
        let (y, button) = (self.middle(), self.button(GroupAction::SelectAll));
        let mut x = self.rect.left() + m::CELL_PAD;
        if let Some(color) = text.tag {
            painter.circle_filled(v2(x + m::TAG_DOT / 2.0, y), m::TAG_DOT / 2.0, color);
            x += m::TAG_DOT + GAP;
        }
        let mut count = String::new();
        if let Some(n) = text.count {
            let _ = write!(count, "{n}");
        }
        let count = painter.shape(&count, Size::Small, p.text_secondary);
        let count_width = f32::from(count.width());
        // The label gives way to the count and the button in a narrow head (one column of the list view).
        let room = (button.left() - GAP - x - count_width - GAP).max(0.0);
        let (label, _) = painter.name_line_in(text.label, Size::Body, text.tag.unwrap_or(p.accent), room);
        painter.line(&label, x, y, Size::Body);
        x += f32::from(label.width()) + GAP;
        if text.count.is_some() {
            painter.line(&count, x, y + 1.0, Size::Small);
            x += count_width + GAP;
        }
        let line = Rect::from_min_max(v2(x, y), v2(button.left() - GAP, y + 1.0));
        if line.is_positive() {
            painter.rect(line, 0.0, p.divider);
        }
        let over = hovered == Some(GroupAction::SelectAll);
        if over {
            painter.rect(button, m::RADIUS_CONTROL as f32, mix(p.content, p.text, 0.08));
        }
        select_all_icon(painter, button.center(), if over { p.text } else { p.text_secondary });
    }
}

/// The icon of [`GroupAction::SelectAll`]: a checked box, centered on `center`.
fn select_all_icon(painter: &mut Painter, center: V2, color: Rgba) {
    let o = center - v2(ICON / 2.0, ICON / 2.0);
    painter.stroke(Rect::from_min_max(o + v2(1.5, 1.5), o + v2(12.5, 12.5)), 2.0, 1.2, color);
    painter.polyline(&[o + v2(4.0, 7.2), o + v2(6.0, 9.2), o + v2(10.0, 4.8)], 1.3, color);
}

impl ListCore {
    /// The action of a group's head under window point `p` in the last paint's layout, not on the scroll bar.
    pub fn group_hit(&self, p: V2) -> Option<GroupHit> {
        let vp = self.viewport();
        if !vp.body().contains(p) || vp.scroll().on_bar(p) {
            return None;
        }
        let n = self.shown().view().len();
        let group = vp.layout().group_at(vp.to_content(p), n)?;
        let head = GroupHead::new(vp.layout().group_head(group, n).translate(vp.origin()));
        head.action_at(p).map(|action| GroupHit { group, action })
    }
}

/// Paints the heads of the groups with visible rows.
pub(super) fn paint_heads(rcx: &mut RowsCx<'_, '_>, painter: &mut Painter, frame: &Frame, ic: &mut IconCtx) {
    let (heads, starts) = (rcx.groups, frame.layout.groups());
    let core = &*rcx.vcx.core;
    let n = core.shown().view().len();
    let visible = frame.layout.visible(frame.viewport, n);
    let (Some(first), Some(last)) = (starts.group_of(visible.start()), starts.group_of(visible.end().back(1))) else {
        return;
    };
    let hovered = core.pointer().group;
    let tag_colors = rcx.vcx.status().tag_colors;
    let mut label = String::new();
    for (g, head) in heads.iter().enumerate().take(last.as_usize() + 1).skip(first.as_usize()) {
        let group = GroupIx::new(g);
        let rect = frame.screen_rect(frame.layout.group_head(group, n));
        let clip = rect.intersect(frame.clip);
        if !clip.is_positive() {
            continue;
        }
        label.clear();
        rcx.facts.group_label(core, head.label, &mut *ic.icons, &mut label);
        let text = HeadText {
            label: &label,
            // A duplicate group's title names its files.
            count: (!matches!(head.label, GroupLabel::Duplicate(_))).then_some(head.rows),
            tag: match head.label {
                GroupLabel::Tag(bit) => tag_colors.get(bit.position()).copied(),
                _ => None,
            },
        };
        let hovered = hovered.filter(|hit| hit.group == group).map(|hit| hit.action);
        painter.clipped(clip, |pt| GroupHead::new(rect).paint(pt, &text, hovered, ic.palette));
    }
}
