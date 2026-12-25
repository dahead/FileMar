//! One frame of the column view: the strip's columns, each folder on the way and the folder under the cursor in a
//! column of its own rows (icon with a user folder's own icon and a favorite's star, name, tag dots, a folder's arrow; the row the way leads through on a gray ground; the groups'
//! heads of "Group by"; a line of text for an empty folder and for one that cannot be read), and the active column
//! with the list's rows.

use super::{Columns, LOOK};
use crate::active::{ActiveFrame, Pointer, arrow};
use crate::model::{ColumnId, ColumnRole, ColumnWidth, IconSize, ItemMarks, SideSpot, SideState, Strip, StripHit};
use crate::sides::{DropAt, SideColumn};
use crate::theme as tc;
use filemar_core::folder_colors::FolderColors;
use filemar_fs::listing::{Row, Rows};
use filemar_fs::path::{PathCase, Place};
use filemar_fs::tags::TagSet;
use filemar_i18n::t;
use filemar_ui_base::anim::Anim;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;
use filemar_view::layout::Layout;
use filemar_view::marks;
use filemar_view::paint::{self, IconCtx, ItemPlace, ItemState, ListedItem};
use filemar_view::rows::{GroupAction, HeadText, listing_label};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_host::{IconGeneration, PlacesIn, with_icons};
use gpui::{App, Bounds, CursorStyle, Hitbox, Pixels, Rgba, Window};
use std::collections::HashSet;

/// What a side column's paint needs besides the column.
pub(crate) struct SideFrame<'a> {
    /// The size of the rows' icons.
    pub(crate) icon: f32,
    pub(crate) pointer: V2,
    /// The colors the user gave folders.
    pub(crate) colors: &'a FolderColors,
    /// The favorites and tags marked on the items, and the tags' colors by bit.
    pub(crate) marks: &'a ItemMarks,
    pub(crate) tag_colors: &'a [Rgba],
    pub(crate) case: PathCase,
    /// The list's icon requests, which the columns' icons belong to.
    pub(crate) generation: IconGeneration,
}

/// What the app knows of a side column's items: the user folders among them, and the names of those cut to the
/// clipboard.
pub(crate) struct ColumnFacts {
    places: PlacesIn,
    cut: HashSet<String>,
}

/// What of a side column is marked in a frame.
#[derive(Clone, Copy)]
pub(crate) struct RowMarks {
    /// The row or group head's fold button under the pointer.
    hovered: Option<SideSpot>,
    /// Where a file drag over the column would land.
    drop: Option<DropAt>,
    /// The list is the unfocused half of a split view: a picked row is gray.
    inactive: bool,
}

impl Columns {
    /// The size of the rows' icons, from the tab's look.
    pub(crate) fn icon_size(vcx: &ViewRead<'_>) -> IconSize {
        LOOK.get(vcx.status().look).icon()
    }

    /// Paints a frame into `bounds`.
    pub(crate) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = Rect::from_bounds(bounds);
        self.area = area;
        if self.sides.sync(vcx, cx) {
            // Another folder: the strip rests again, and what the pointer met is gone.
            (self.slide, self.hover, self.thumb) = (None, None, None);
        }
        self.select_first(vcx);
        let icon = Self::icon_size(&vcx.read()).as_points();
        let thumbnails = vcx.host().prefs(cx).row_thumbnails(icon);
        // After the shown folder's column the strip keeps room for the column of the folder under the cursor, only
        // while there is one (or one comes): on a file the columns and the preview use the width.
        let active = self.sides.active();
        let slots = active.position() + 1 + usize::from(self.sides.peeking());
        let case = vcx.host().path_case();
        // Each column as wide as its folder has it; the one whose divider is dragged follows the pointer.
        let widths: Vec<ColumnWidth> = (0..slots)
            .map(|at| {
                let folder = self.sides.folder_of(ColumnId::new(at));
                let dragged = self.resize.as_ref().filter(|resize| Some(&resize.folder) == folder);
                dragged.and_then(|resize| resize.width).unwrap_or_else(|| self.prefs.width_of(folder, case))
            })
            .collect();
        let resting = Strip::resting(area, widths.iter().copied(), active);
        let (now, glide) = (filemar_ui_base::anim::now(), self.motion.duration(tc::STRIP_GLIDE));
        let scroll = match self.slide {
            // Scrolled by the user: it stays there, and a later glide starts from there.
            Some(scroll) => {
                let scroll = scroll.min(resting.max_scroll());
                self.glide = Some(Anim::new(scroll));
                scroll
            }
            None => {
                let anim = self.glide.get_or_insert(Anim::new(resting.scroll()));
                anim.set(resting.scroll(), now, glide);
                anim.get(now, glide)
            }
        };
        let gliding = self.slide.is_none() && self.glide.is_some_and(|anim| anim.is_moving(now, glide));
        let strip = Strip::new(area, widths, scroll);
        self.strip = Some(strip.clone());
        let pointer = Pointer { at: V2::from_point(window.mouse_position()), over: hitbox.is_hovered(window) };
        vcx.core.pointer_mut().pos = pointer.at;
        let old_tip = vcx.core.pointer().tip.map(|t| t.1);
        vcx.core.pointer_mut().tip = None;
        let (scale, palette) = (window.scale_factor(), vcx.core.palette());
        let fit = self.fit.take();
        let mut fitted = None;
        // The user folders and the cut items among those of the side columns in view.
        let cut_in = |folder: &Place| match vcx.host().cut_marks(cx) {
            Some(cut) if case.same_path(cut.folder, &folder.to_path()) => cut.names.clone(),
            Some(_) | None => HashSet::new(),
        };
        let places_in =
            |folder: &Place| folder.local_folder().map(|folder| vcx.host().places_in(folder, cx)).unwrap_or_default();
        let facts: Vec<(ColumnId, ColumnFacts)> = self
            .sides
            .columns()
            .filter(|(id, _)| strip.shows(*id))
            .map(|(id, side)| (id, ColumnFacts { places: places_in(&side.folder), cut: cut_in(&side.folder) }))
            .collect();
        with_icons(vcx.host(), cx, |icons, cx| {
            let generation = vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            let mut ic = IconCtx::new(icons, scale, thumbnails, vcx.core, &pt);
            let hover = self.hover.filter(|_| pointer.over);
            let frame = SideFrame {
                icon,
                pointer: pointer.at,
                colors: &self.colors,
                marks: &self.marks,
                tag_colors: &self.tag_colors,
                case,
                generation,
            };
            pt.clipped(area, |pt| {
                pt.rect(area, 0.0, palette.content);
                for (id, side) in self.sides.columns_mut() {
                    if let Some((_, facts)) = facts.iter().find(|(column, _)| *column == id) {
                        let marks = RowMarks {
                            hovered: hover.and_then(|(column, spot)| (column == id).then_some(spot)),
                            drop: self.drop.and_then(|(column, at)| (column == id).then_some(at)),
                            inactive: vcx.core.viewport().inactive(),
                        };
                        side.paint(pt, &mut ic, strip.column(id), marks, facts, &frame);
                    }
                }
                let active = ActiveFrame { column: strip.column(active), view: area, icon, pointer };
                self.active.paint(vcx, pt, &mut ic, active);
            });
            filemar_view::paint::icons_painted(vcx.core, &mut pt, &mut ic);
            if let Some(folder) = fit {
                let width = self.fitting(vcx, &mut pt, &folder, icon);
                fitted = width.map(|width| (folder, width));
            }
        });
        if let Some((folder, width)) = fitted {
            self.give_width(vcx, folder, width, cx);
        }
        if vcx.core.pointer().tip.map(|t| t.1) != old_tip {
            vcx.notify(); // the tooltip target moved (render places it)
        }
        if self.resize.is_some() || (pointer.over && matches!(self.hit(pointer.at), StripHit::Divider(_))) {
            window.set_cursor_style(CursorStyle::ResizeLeftRight, &hitbox);
        }
        if gliding || (self.active.pressed() && vcx.core.band_autoscroll()) {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

impl Columns {
    /// The width that shows every name of the column of `folder` in full, for icons of `icon` points (`None`: no
    /// column shows the folder, or it has no items to go by).
    fn fitting(&self, vcx: &ViewMut<'_>, pt: &mut Painter, folder: &Place, icon: f32) -> Option<ColumnWidth> {
        // What a row needs besides its name: the margins, the icon, the arrow and the column's hairline.
        let beside = 2.0 * m::LIST_MARGIN + 2.0 * m::CELL_PAD + icon + m::ICON_GAP + tc::ARROW_ROOM + tc::DIVIDER;
        let ink = vcx.core.palette().text;
        let mut longest: Option<f32> = None;
        // Names wider than the widest column need no measuring: the column gets no wider.
        let mut measure = |name: &str| {
            if longest.is_none_or(|longest| longest + beside < ColumnWidth::MAX) {
                let width = f32::from(pt.shape(name, Size::Body, ink).width());
                longest = Some(longest.map_or(width, |longest| longest.max(width)));
            }
        };
        if self.sides.folder() == Some(folder) {
            let core = &*vcx.core;
            core.shown().view().iter().for_each(|&item| measure(core.listing().name(item)));
        } else {
            let (_, side) = self.sides.columns().find(|(_, side)| side.folder == *folder)?;
            side.names().for_each(&mut measure);
        }
        longest.map(|longest| ColumnWidth::points((longest + beside).ceil()))
    }

    /// After Right went into a folder: once its items are there, the cursor goes to the first of them.
    fn select_first(&mut self, vcx: &mut ViewMut<'_>) {
        let Some(folder) = &self.enter_first else { return };
        if vcx.core.folder() != folder.as_path() {
            self.enter_first = None;
        } else if !vcx.is_loading() {
            self.enter_first = None;
            if let Some(&first) = vcx.core.shown().view().first() {
                vcx.core.select().only(first);
                vcx.core.viewport_mut().scroll_mut().to_item = Some(first);
                vcx.core.viewport_mut().set_keyboard_focus(true);
            }
        }
    }
}

impl SideColumn {
    /// Paints the column in `column` (window coordinates): its ground, the hairline at its right edge and the rows
    /// in view (a user folder with its own icon, a cut item faded, a favorite with its star, the tags as dots after the
    /// name), with what `marks` names: the row under the pointer, and where a file drag would land (a folder's row as
    /// the list's rows show a drop target, or a frame around the whole column).
    pub(crate) fn paint(
        &mut self,
        pt: &mut Painter,
        ic: &mut IconCtx,
        column: Rect,
        RowMarks { hovered, drop, inactive }: RowMarks,
        ColumnFacts { places, cut }: &ColumnFacts,
        f: &SideFrame<'_>,
    ) {
        let p = ic.palette;
        let body = Rect::from_min_max(column.min, v2(column.right() - tc::DIVIDER, column.bottom()));
        self.body = body;
        if drop == Some(DropAt::Column) {
            pt.stroke(body.shrink2(v2(1.0, 1.0)), p.control_radius(), 1.0, p.accent);
        }
        pt.rect(body, 0.0, p.content);
        pt.rect(Rect::from_min_max(v2(body.right(), column.top()), column.max), 0.0, p.divider);
        let side = match &self.state {
            SideState::Loading => return,
            SideState::Failed(failure) => return note(pt, body, t(failure.message()), paint::ERROR),
            SideState::Ready(side) if side.shown().is_empty() => {
                return note(pt, body, t("common.folder_empty"), p.text_tertiary);
            }
            SideState::Ready(side) => side,
        };
        let listing = side.listing();
        let ink = match self.role {
            ColumnRole::Ancestor { .. } => p.text,
            ColumnRole::Peek => p.text_secondary,
        };
        let width = (body.width() - 2.0 * m::LIST_MARGIN).max(0.0);
        let top = m::LIST_MARGIN;
        let row_h = tc::row_height(f.icon);
        self.layout = Layout::Details { row_h, top, width, groups: self.rows.starts().clone() };
        let n = self.rows.items().len();
        self.scroll.update(self.layout.content_size(n, body.size()), body.size());
        if std::mem::take(&mut self.reveal)
            && let Some(at) = self.marked
        {
            self.scroll.show(self.layout.reveal_rect(Row::new(at)), 0.0);
        }
        let origin = self.origin();
        let visible = self.layout.visible(Rect::from_min_size(self.scroll.offset, body.size()), n);
        pt.clipped(body, |pt| {
            for row in visible {
                let (at, item) = (row.as_usize(), self.rows.items()[row.as_usize()]);
                let it = listing.item(item);
                let row = self.layout.item_rect(row).translate(origin);
                let (mut under, mut ink) = (p.content, ink);
                if drop == Some(DropAt::Row(at)) {
                    let state = ItemState { drop_target: true, ..Default::default() };
                    let skin = paint::background(
                        pt,
                        ItemPlace::Row(row.shrink2(v2(0.0, p.look.sizes().rows.list_inset))),
                        state,
                        p,
                    );
                    (under, ink) = (skin.under, skin.ink);
                } else if self.picked_row() == Some(at) {
                    let hovered = hovered == Some(SideSpot::Row(at));
                    let state = ItemState { selected: true, hovered, inactive, ..Default::default() };
                    let skin = paint::background(
                        pt,
                        ItemPlace::Row(row.shrink2(v2(0.0, p.look.sizes().rows.list_inset))),
                        state,
                        p,
                    );
                    (under, ink) = (skin.under, skin.ink);
                } else if let Some(fill) = tc::side_fill(p, self.marked == Some(at), hovered == Some(SideSpot::Row(at)))
                {
                    under = fill;
                    pt.rect(row.shrink2(v2(0.0, p.look.sizes().rows.list_inset)), p.control_radius(), under);
                }
                let faint = it.is_hidden() || cut.contains(listing.name(item));
                let opacity = if faint { m::HIDDEN_OPACITY } else { 1.0 };
                let cy = row.center().y;
                let icon = Rect::from_center_size(v2(row.left() + m::CELL_PAD + f.icon / 2.0, cy), v2(f.icon, f.icon));
                let (name, is_dir) = (listing.os_name(item), it.is_dir());
                let local = self.folder.local_folder().filter(|_| is_dir && !f.colors.is_empty());
                let color = local.and_then(|folder| f.colors.inherited(&folder.join(name)));
                let listed = ListedItem {
                    listing,
                    item,
                    folder: &self.folder,
                    generation: Some(f.generation),
                    color,
                    place: is_dir.then(|| places.icon_of(name, f.case)).flatten(),
                    favorite: f.marks.is_favorite(&self.folder, name, is_dir, f.case),
                    opacity,
                };
                paint::listed_icon(pt, ic, icon, &listed, f.icon, under);
                let x0 = icon.right() + m::ICON_GAP;
                let max = (row.right() - tc::ARROW_ROOM - x0).max(0.0);
                let tags = side.tags_of(item).map_or(TagSet::EMPTY, |tags| f.marks.tag_set(tags));
                let dots = if tags.is_empty() { 0.0 } else { marks::dots_width(tags) + m::TAG_GAP };
                let (line, _) = pt.name_line(listing.name(item), faded(ink, opacity), (max - dots).max(0.0));
                pt.line(&line, x0, cy, Size::Body);
                if !tags.is_empty() {
                    let left = x0 + f32::from(line.width()) + m::TAG_GAP;
                    marks::paint_dots(pt, left, cy, tags, f.tag_colors, under);
                }
                if it.is_dir() {
                    arrow(pt, row, p.text_tertiary);
                }
            }
            self.paint_heads(pt, ic, visible, hovered);
        });
        self.scroll.paint(pt, body, f.pointer, filemar_view::scroll::IdleBar::Hidden, p);
    }
}

impl SideColumn {
    /// Paints the heads of the groups beside the `visible` rows, the pinned one over them; `hovered` names the fold
    /// button under the pointer.
    fn paint_heads(&self, pt: &mut Painter, ic: &mut IconCtx, visible: Rows, hovered: Option<SideSpot>) {
        let SideState::Ready(side) = &self.state else { return };
        let n = self.rows.items().len();
        let mut label = String::new();
        for placed in self.layout.heads_beside(visible, self.seen(), n) {
            let group = placed.group;
            let Some(head) = self.rows.heads().get(group.as_usize()) else { continue };
            label.clear();
            listing_label(side.listing(), head.label, &mut *ic.icons, &mut label);
            // Side columns are not grouped by tags or duplicates: no tag colors, and every head shows its count.
            let text = HeadText { label: &label, count: Some(head.rows), tag: None };
            let over = (hovered == Some(SideSpot::Fold(group))).then_some(GroupAction::ToggleCollapsed);
            self.head(placed).paint(pt, &text, over, ic.palette, ic.palette.content);
        }
    }
}

/// The text a column shows instead of items (an empty folder, a folder that cannot be read), at its top.
fn note(pt: &mut Painter, body: Rect, text: &str, color: gpui::Rgba) {
    let beside = m::LIST_MARGIN + m::CELL_PAD;
    let mut at = v2(body.left() + beside, body.top() + m::LIST_MARGIN + m::LIST_ROW_HEIGHT / 2.0);
    pt.clipped(body, |pt| {
        for line in pt.wrap(text, Size::Body, body.width() - 2.0 * beside) {
            pt.text(at, Align::Left, line, Size::Body, color);
            at.y += pt.line_height(Size::Body);
        }
    });
}
