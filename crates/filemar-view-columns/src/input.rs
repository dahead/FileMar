//! The mouse of the column view. What happens on the active column goes to the list's own rows (selecting, the
//! rubber band, dragging, the context menu, the wheel). On a side column a press on a row picks its item, so a drag
//! takes it along and a right click opens the item menu for it; a click on the row takes the tab to the
//! column's folder and selects the row's item (a single click or only a double click, by the setting), a double
//! click on a file opens it, a middle click on a folder opens it in a new tab; its scroll bar can be dragged, and
//! the wheel scrolls it; the button in a group's head collapses the group or shows it again. Shift+wheel and a sideways wheel scroll the strip. Dragging the line at a column's right
//! edge changes the width of that column; on release the settings keep it as the width of the column's folder. A
//! double click on the line fits the column to its longest name. A click on the free ground beside the
//! columns lets the selection go, a right click there opens the context menu of the shown folder.

use super::{Columns, Resize};
use crate::model::{ColumnId, ColumnWidth, SideClick, SideSpot, StripHit};
use crate::sides::{DropAt, SideItem};
use crate::theme as tc;
use filemar_fs::path::{ItemPath, Place};
use filemar_ui_base::geom::V2;
use filemar_ui_base::theme::metrics as m;
use filemar_view::view_cx::{ListRequest, ViewEvent, ViewMut};
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use gpui::{App, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollEvent, Window, px};

/// GPUI reports a wheel notch as this many lines; the rows a notch scrolls are filemar's own setting.
const LINES_PER_NOTCH: f32 = 3.0;

/// A press on a side column's row: its item and the folder the tab goes to when it was a click.
pub(crate) struct SidePress {
    item: SideItem,
    folder: Place,
}

impl Columns {
    /// What of the strip lies under window point `p` (the shown folder's column has no rows of its own here: they
    /// are the list's).
    pub(crate) fn hit(&self, p: V2) -> StripHit {
        let Some(strip) = &self.strip else { return StripHit::Outside };
        // A column that shows a folder on this computer has a line to drag at its right edge; the free room kept
        // for the peek column has none.
        let shown = |column: &ColumnId| self.sides.folder_of(*column).is_some();
        if let Some(column) = strip.divider_at(p, m::COLUMN_GRIP).filter(shown) {
            return StripHit::Divider(column);
        }
        if let Some(column) = strip.column_at(p)
            && let Some(group) = self.sides.column(column).and_then(|side| side.fold_at(p))
        {
            return StripHit::Fold { column, group };
        }
        strip.hit(p, |column| self.sides.column(column)?.row_at(p))
    }

    /// The divider was let go: the width its column has now goes into the settings, as its folder's own.
    fn resized(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        if let Some(Resize { folder, width: Some(width), .. }) = self.resize.take() {
            self.give_width(vcx, folder, width, cx);
        }
        vcx.notify();
    }

    /// Gives the column of `folder` the width `width` in the settings.
    pub(crate) fn give_width(&mut self, vcx: &mut ViewMut<'_>, folder: Place, width: ColumnWidth, cx: &mut App) {
        let case = vcx.host().path_case();
        vcx.host()
            .change_views(cx, &mut |views| super::PREFS.change(views, |p| p.give_width(folder.clone(), width, case)));
        self.prefs = super::PREFS.get(vcx.host().view_sections(cx));
        vcx.notify();
    }

    /// The side column under window point `p`.
    fn side_at(&self, p: V2) -> Option<ColumnId> {
        self.strip.as_ref()?.column_at(p).filter(|&column| self.sides.column(column).is_some())
    }

    /// Where a file drag at window point `p` over a side column would land: the folder of the row under it, else
    /// the column's own folder; nowhere inside an archive.
    pub(crate) fn side_drop(&self, p: V2) -> Option<(ColumnId, DropAt, Place)> {
        let column = self.side_at(p)?;
        let side = self.sides.column(column)?;
        let folder = side.row_at(p).and_then(|row| Some((row, side.item(row).filter(SideItem::is_folder)?)));
        let (at, place) = match folder {
            Some((row, item)) => (DropAt::Row(row), item.place),
            None => (DropAt::Column, side.folder.clone()),
        };
        place.takes_items().then_some((column, at, place))
    }

    /// Opens `item`: the tab goes into a folder or an archive, a file opens with its program.
    fn open(vcx: &mut ViewMut<'_>, item: SideItem) {
        if let Some(place) = vcx.host().opens_as(&item.place, item.kind) {
            return vcx.request(ListRequest::Navigate { place, reselect: None });
        }
        // Files inside an archive or on a server have no lasting path on this computer: they are not remembered.
        if let Some(path) = item.place.local_folder() {
            vcx.emit(ViewEvent::Opened(vec![ItemPath::Local(path.clone())]));
        }
        if let Some(at) = item.place.into_item_location() {
            vcx.request(ListRequest::OpenFiles(vec![at]));
        }
    }

    /// Takes the tab to `folder`, where `item` is selected.
    fn go(&mut self, vcx: &mut ViewMut<'_>, SidePress { item, folder }: SidePress) {
        vcx.request(ListRequest::EndTypeAhead);
        vcx.request(ListRequest::Navigate { place: folder, reselect: Some(vec![item.name.clone()]) });
        self.clicked = Some(item);
    }

    /// Picks the item in row `row` of side column `column`; the list's selection goes.
    fn pick(&mut self, vcx: &mut ViewMut<'_>, column: ColumnId, row: usize) {
        if self.sides.pick(column, row) {
            vcx.core.select().clear();
            vcx.core.viewport_mut().set_keyboard_focus(false);
        }
    }

    /// The button pressed on a side column's row went up at a place where it is a click (`dragged`: it was not).
    fn side_release(&mut self, vcx: &mut ViewMut<'_>, dragged: bool) {
        vcx.core.pointer_mut().drag_armed = false;
        if let Some(press) = self.press.take()
            && !dragged
            && self.prefs.side_click == SideClick::Single
        {
            self.go(vcx, press);
        }
        vcx.notify();
    }

    /// A press on row `row` of side column `column`.
    fn side_press(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, column: ColumnId, row: usize) {
        let Some(side) = self.sides.column(column) else { return };
        let Some(item) = side.item(row) else { return };
        let double = e.click_count >= 2;
        match e.button {
            MouseButton::Left if double && !item.is_folder() => Self::open(vcx, item),
            MouseButton::Left => {
                let press = SidePress { item, folder: side.folder.clone() };
                match self.prefs.side_click {
                    SideClick::Double if double => self.go(vcx, press),
                    // The release tells a click from a drag.
                    SideClick::Single | SideClick::Double => {
                        self.pick(vcx, column, row);
                        vcx.core.pointer_mut().drag_armed = true;
                        self.press = Some(press);
                    }
                }
            }
            MouseButton::Right => {
                self.pick(vcx, column, row);
                vcx.emit(ViewEvent::ContextMenu(e.position));
            }
            MouseButton::Middle if item.is_folder() => vcx.emit(ViewEvent::OpenInNewTab(item.place)),
            _ => {}
        }
    }

    /// Scrolls the strip sideways by `dx` (positive: the columns move right).
    fn slide_by(&mut self, dx: f32) {
        if let Some(strip) = &self.strip {
            self.slide = Some((strip.scroll() - dx).clamp(0.0, strip.max_scroll()));
        }
    }
}

impl ViewMouse for Columns {
    fn press_to(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, cx: &mut App) -> PressTo {
        let p = V2::from_point(e.position);
        let left = e.button == MouseButton::Left;
        // The second click of a double click that began on a side column's row: the columns may have moved under
        // the pointer since, so it is for what the first click met.
        if let Some(item) = self.clicked.take().filter(|_| left && e.click_count == 2) {
            Self::open(vcx, item);
            return PressTo::Taken;
        }
        if left
            && let StripHit::Divider(column) = self.hit(p)
            && let Some(strip) = &self.strip
            && let Some(folder) = self.sides.folder_of(column).cloned()
        {
            if e.click_count >= 2 {
                // A column with a width of its own gets the standard width back, any other fits its names.
                if self.prefs.has_own_width(&folder, vcx.host().path_case()) {
                    let standard = self.prefs.width();
                    self.give_width(vcx, folder, standard, cx);
                } else {
                    self.fit = Some(folder);
                }
            } else {
                // The strip stays where it is while the column changes its width under the pointer.
                self.slide = Some(strip.scroll());
                self.resize = Some(Resize { column, folder, width: None });
            }
            vcx.notify();
            return PressTo::Taken;
        }
        if self.active.holds(p) {
            self.active.press(e);
            self.sides.drop_pick();
            return PressTo::Rows;
        }
        if left
            && let Some(column) = self.side_at(p)
            && self.sides.column_mut(column).is_some_and(|side| side.scroll.press(p))
        {
            self.thumb = Some(column);
            vcx.notify();
            return PressTo::Taken;
        }
        PressTo::View
    }

    /// A press on a side column or on the free ground.
    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut Window, _: &mut App) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        match (self.hit(p), e.button) {
            (StripHit::Row { column, row }, _) => self.side_press(vcx, e, column, row),
            (StripHit::Fold { column, group }, MouseButton::Left) => {
                if let Some(side) = self.sides.column_mut(column) {
                    side.toggle_group(group);
                }
            }
            (StripHit::Column(_), MouseButton::Left) => _ = self.sides.drop_pick(),
            (StripHit::Fold { .. } | StripHit::Column(_) | StripHit::Divider(_), _) => {}
            (StripHit::Outside, MouseButton::Left) => {
                if !(e.modifiers.control || e.modifiers.platform || e.modifiers.shift) {
                    vcx.core.select().clear();
                    self.sides.drop_pick();
                }
            }
            (StripHit::Outside, MouseButton::Right) => {
                vcx.core.select().clear();
                self.sides.drop_pick();
                vcx.emit(ViewEvent::ContextMenu(e.position));
            }
            (StripHit::Outside, _) => {}
        }
        vcx.notify();
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, cx: &mut App) -> Option<RowsMove> {
        let p = V2::from_point(e.position);
        if let Some(resize) = &mut self.resize {
            match (e.pressed_button == Some(MouseButton::Left), &self.strip) {
                (true, Some(strip)) => {
                    resize.width = Some(strip.width_for(resize.column, p.x));
                    vcx.notify();
                }
                _ => self.resized(vcx, cx),
            }
            return None;
        }
        if let Some(column) = self.thumb {
            if e.pressed_button == Some(MouseButton::Left)
                && self.sides.column_mut(column).is_some_and(|side| side.scroll.drag_to(p))
            {
                vcx.notify();
            } else {
                self.release_thumb();
            }
            return None;
        }
        if self.press.is_some() && (e.pressed_button != Some(MouseButton::Left) || cx.has_active_drag()) {
            self.press = None;
        }
        // Over a divider (the resize cursor shows) nothing is under the pointer.
        let on_divider = over && !self.active.pressed() && matches!(self.hit(p), StripHit::Divider(_));
        if on_divider {
            self.hover = None;
            vcx.notify();
            return Some(RowsMove::Exit);
        }
        if let Some(rows) = self.active.mouse_move(e, over) {
            if self.hover.take().is_some() {
                vcx.notify();
            }
            return Some(rows);
        }
        let hover = match self.hit(p) {
            StripHit::Row { column, row } if over => Some((column, SideSpot::Row(row))),
            StripHit::Fold { column, group } if over => Some((column, SideSpot::Fold(group))),
            _ => None,
        };
        if hover != self.hover {
            self.hover = hover;
            vcx.notify();
        } else if over && self.side_at(p).is_some() {
            vcx.notify(); // a scroll bar under the pointer shows it
        }
        Some(RowsMove::Exit)
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, cx: &mut App) -> bool {
        if e.button != MouseButton::Left {
            return false;
        }
        if self.resize.is_some() {
            self.resized(vcx, cx);
            return false;
        }
        if self.release_thumb() {
            vcx.notify();
            return false;
        }
        if !self.active.pressed() {
            self.side_release(vcx, cx.has_active_drag());
            return false;
        }
        self.active.release()
    }

    /// With Ctrl the wheel zooms, wherever it is; Shift+wheel and a sideways wheel scroll the strip; else the wheel
    /// scrolls the column under it: the list's rows in the active column, a side column's own rows.
    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollEvent, _: &mut App) -> bool {
        if e.modifiers.control || e.modifiers.platform {
            return true;
        }
        let p = V2::from_point(e.position);
        let icon = Self::icon_size(&vcx.read()).as_points();
        let line = tc::row_height(icon) * self.scroll_lines.max(1) as f32 / LINES_PER_NOTCH;
        let d = e.delta.pixel_delta(px(line));
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        let sideways = if e.modifiers.shift && dx == 0.0 { dy } else { dx };
        if sideways != 0.0 && (e.modifiers.shift || dx.abs() > dy.abs()) {
            self.slide_by(sideways);
            vcx.notify();
            return false;
        }
        if self.active.holds(p) {
            return true;
        }
        if let Some(side) = self.side_at(p).and_then(|column| self.sides.column_mut(column))
            && side.scroll.by(filemar_ui_base::geom::v2(0.0, dy))
        {
            vcx.notify();
        }
        false
    }
}

impl Columns {
    /// Lets a dragged scroll bar of a side column go; returns whether one was held.
    fn release_thumb(&mut self) -> bool {
        match self.thumb.take().and_then(|column| self.sides.column_mut(column)) {
            Some(side) => side.scroll.release(),
            None => false,
        }
    }
}
