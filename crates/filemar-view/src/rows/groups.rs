//! The groups' heads ("Group by"), the same in every view the rows component paints: the group's text (in the tag's
//! color behind its dot for a tag's group), its item count small and gray, a line, and at the right the icons of
//! what a click does with the group ([`GroupAction`]): collapsing it or showing it again, and inverting the
//! selection of its items, where its rows select ([`HeadActions`]). [`GroupHead`] is one head on screen: it paints
//! itself (a pinned one on the rows' ground, which it covers) and answers which action is under the pointer. [`listing_label`] writes the text of a head that the listing
//! alone names.

use super::header::solid_arrow;
use super::{Frame, RowsCx};
use crate::core::ListCore;
use crate::layout::{GroupIx, HeadPin, PlacedHead};
use crate::paint::IconCtx;
use crate::view_host::ItemIcons;
use filemar_fs::listing::{FileType, GroupLabel, Listing, Rows};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size};
use filemar_ui_base::theme::look::{ArrowForm, EffectMark, Part, State};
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
    /// Selects the group's items that were not selected and unselects the others; the rest of the selection stays.
    InvertSelection,
    /// Collapses the group (only its head stays) or shows its items again.
    ToggleCollapsed,
}

/// Whether a group shows its items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupFold {
    Open,
    /// Only the head is shown.
    Collapsed,
}

impl GroupFold {
    /// The fold of a group that shows `rows`: every group has items, so one without rows is collapsed.
    pub fn of(rows: Rows) -> GroupFold {
        if rows.is_empty() { GroupFold::Collapsed } else { GroupFold::Open }
    }

    /// The actions a head offers, from its right edge leftwards: there is nothing to select in a collapsed group.
    const fn actions(self) -> &'static [GroupAction] {
        match self {
            GroupFold::Open => &[GroupAction::ToggleCollapsed, GroupAction::InvertSelection],
            GroupFold::Collapsed => &[GroupAction::ToggleCollapsed],
        }
    }
}

/// What the heads of some rows let the user do with their groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadActions {
    /// Collapse the group and invert the selection of its items: the list's own rows.
    FoldAndSelect,
    /// Only collapse the group: rows that select nothing (the side columns of the columns view).
    FoldOnly,
}

impl HeadActions {
    const fn allows(self, action: GroupAction) -> bool {
        match (self, action) {
            (HeadActions::FoldAndSelect, _) | (HeadActions::FoldOnly, GroupAction::ToggleCollapsed) => true,
            (HeadActions::FoldOnly, GroupAction::InvertSelection) => false,
        }
    }
}

/// An action of a group's head under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupHit {
    pub group: GroupIx,
    pub action: GroupAction,
}

/// What a head says about its group.
pub struct HeadText<'a> {
    pub label: &'a str,
    /// The group's item count (`None`: the label says it).
    pub count: Option<u32>,
    /// The color of the tag the group is of.
    pub tag: Option<Rgba>,
}

/// A group's head on screen.
pub struct GroupHead {
    rect: Rect,
    pin: HeadPin,
    fold: GroupFold,
    actions: HeadActions,
}

impl GroupHead {
    /// The head `placed` (window coordinates) of a group folded as `fold`, with the buttons of `actions`.
    pub fn new(placed: PlacedHead, fold: GroupFold, actions: HeadActions) -> GroupHead {
        GroupHead { rect: placed.rect, pin: placed.pin, fold, actions }
    }

    fn middle(&self) -> f32 {
        self.rect.bottom() - MIDDLE
    }

    /// The buttons of the head's actions, from its right edge leftwards.
    fn buttons(&self) -> impl Iterator<Item = (GroupAction, Rect)> + '_ {
        let (right, y) = (self.rect.right() - m::CELL_PAD - BUTTON / 2.0, self.middle());
        let button = move |at: usize| Rect::from_center_size(v2(right - at as f32 * BUTTON, y), v2(BUTTON, BUTTON));
        let offered = self.fold.actions().iter().copied().filter(|&action| self.actions.allows(action));
        offered.enumerate().map(move |(at, action)| (action, button(at)))
    }

    /// The action whose button is at `p`.
    pub fn action_at(&self, p: V2) -> Option<GroupAction> {
        self.buttons().find(|(_, button)| button.contains(p)).map(|(action, _)| action)
    }

    /// Paints the head; `hovered` is the action under the pointer, `ground` the color of the rows' ground, which a
    /// pinned head covers the rows under it with.
    pub fn paint(
        &self,
        painter: &mut Painter,
        text: &HeadText<'_>,
        hovered: Option<GroupAction>,
        p: &Palette,
        ground: Rgba,
    ) {
        match self.pin {
            HeadPin::Pinned => painter.rect(self.rect, 0.0, ground),
            HeadPin::InPlace => {}
        }
        let y = self.middle();
        // Where the buttons begin: the text and the line end before it.
        let buttons_left = self.buttons().map(|(_, button)| button.left()).fold(self.rect.right(), f32::min);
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
        let room = (buttons_left - GAP - x - count_width - GAP).max(0.0);
        let plain = match p.look.sizes().in_effect {
            EffectMark::Accent => p.accent,
            EffectMark::Form => p.text,
        };
        let (label, _) = painter.name_line_in(text.label, Size::Body, text.tag.unwrap_or(plain), room);
        painter.line(&label, x, y, Size::Body);
        x += f32::from(label.width()) + GAP;
        if text.count.is_some() {
            painter.line(&count, x, y + 1.0, Size::Small);
            x += count_width + GAP;
        }
        let line = Rect::from_min_max(v2(x, y), v2(buttons_left - GAP, y + 1.0));
        if line.is_positive() {
            painter.rect(line, 0.0, p.divider);
            if let Some(groove) = p.surface(Part::Separator, State::Rest).bevel {
                painter.rect(line.translate(v2(0.0, 1.0)), 0.0, groove.light);
            }
        }
        for (action, button) in self.buttons() {
            let over = hovered == Some(action);
            if over {
                painter.rect(button, p.control_radius(), mix(p.content, p.text, 0.08));
            }
            let color = if over { p.text } else { p.text_secondary };
            match action {
                GroupAction::InvertSelection => selection_icon(painter, button.center(), color),
                GroupAction::ToggleCollapsed => {
                    fold_icon(painter, button.center(), self.fold, p.look.sizes().arrows, color)
                }
            }
        }
    }
}

/// The icon of [`GroupAction::InvertSelection`]: a checked box, centered on `center`.
fn selection_icon(painter: &mut Painter, center: V2, color: Rgba) {
    let o = center - v2(ICON / 2.0, ICON / 2.0);
    painter.stroke(Rect::from_min_max(o + v2(1.5, 1.5), o + v2(12.5, 12.5)), 2.0, 1.2, color);
    painter.polyline(&[o + v2(4.0, 7.2), o + v2(6.0, 9.2), o + v2(10.0, 4.8)], 1.3, color);
}

/// The icon of [`GroupAction::ToggleCollapsed`], centered on `center`: a chevron pointing down over the items of an
/// open group, pointing right at a collapsed one.
fn fold_icon(painter: &mut Painter, center: V2, fold: GroupFold, form: ArrowForm, color: Rgba) {
    if form == ArrowForm::Solid {
        let along = match fold {
            GroupFold::Open => v2(0.0, 1.0),
            GroupFold::Collapsed => v2(1.0, 0.0),
        };
        return solid_arrow(painter, center, along, color);
    }
    let o = center - v2(ICON / 2.0, ICON / 2.0);
    let chevron = match fold {
        GroupFold::Open => [v2(3.5, 5.5), v2(7.0, 9.0), v2(10.5, 5.5)],
        GroupFold::Collapsed => [v2(5.5, 3.5), v2(9.0, 7.0), v2(5.5, 10.5)],
    };
    painter.polyline(&chevron.map(|point| o + point), 1.3, color);
}

impl ListCore {
    /// The action of a group's head under window point `p` in the last paint's layout, not on the scroll bar.
    pub fn group_hit(&self, p: V2) -> Option<GroupHit> {
        let vp = self.viewport();
        if !vp.body().contains(p) || vp.scroll().on_bar(p) {
            return None;
        }
        let n = self.shown().view().len();
        let layout = vp.layout();
        let placed = layout.head_at(vp.to_content(p), vp.seen(), n)?;
        let fold = GroupFold::of(layout.groups().rows(placed.group, n));
        let head = GroupHead::new(placed.translate(vp.origin()), fold, HeadActions::FoldAndSelect);
        head.action_at(p).map(|action| GroupHit { group: placed.group, action })
    }
}

/// Paints the heads of the groups beside the visible rows, the pinned one over them.
pub(super) fn paint_heads(rcx: &mut RowsCx<'_, '_>, painter: &mut Painter, frame: &Frame, ic: &mut IconCtx) {
    let (heads, starts) = (rcx.groups, frame.layout.groups());
    let core = &*rcx.vcx.core;
    let n = core.shown().view().len();
    let visible = frame.layout.visible(frame.viewport, n);
    let hovered = core.pointer().group;
    let tag_colors = rcx.vcx.status().tag_colors;
    let mut label = String::new();
    for placed in frame.layout.heads_beside(visible, frame.seen(), n) {
        let (group, placed) = (placed.group, placed.translate(frame.origin));
        let clip = placed.rect.intersect(frame.clip);
        let Some(head) = heads.get(group.as_usize()).filter(|_| clip.is_positive()) else {
            continue;
        };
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
        let fold = GroupFold::of(starts.rows(group, n));
        let head = GroupHead::new(placed, fold, HeadActions::FoldAndSelect);
        painter.clipped(clip, |pt| head.paint(pt, &text, hovered, ic.palette, frame.ground));
    }
}

/// Writes the text of a head that `listing` alone names into `out`: a fixed name, a size or date group, or an
/// extension's type (the system's name, as the details view's Type column shows it). A tag's name and a duplicate
/// group's title are the list's to name: they write nothing here.
pub fn listing_label(listing: &Listing, label: GroupLabel, icons: &mut dyn ItemIcons, out: &mut String) {
    match label {
        GroupLabel::Text(label) => out.push_str(filemar_i18n::t(label)),
        GroupLabel::Size(g) => out.push_str(filemar_i18n::t(g.label())),
        GroupLabel::Date(g) => out.push_str(filemar_i18n::t(g.label())),
        GroupLabel::Extension(id) => {
            let ty = FileType::File(id.and_then(|id| listing.extensions().get(id)).cloned());
            match icons.type_name(&ty) {
                Some(name) => out.push_str(name),
                None => super::type_fallback(&ty, out),
            }
        }
        GroupLabel::Tag(_) | GroupLabel::Duplicate(_) => {}
    }
}
