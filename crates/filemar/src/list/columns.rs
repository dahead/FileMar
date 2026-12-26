//! The list's side of the column header ([`filemar_view::rows::Header`]): it says what the list is, as far as its
//! columns follow from it ([`FileList::list_columns`]), runs what the header answers to the pointer
//! (saves widths and the columns' order in the folder's look, sorts) and builds the column menu (right click on the
//! header: [`ListEvent::ColumnMenu`] with [`FileList::column_menu_entries`]).

use super::{FileList, ListEvent};
use crate::list::view_states::ViewStates;
use filemar_core::settings::ColumnId;
use filemar_fs::path::Place;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::columns::{Needs, order};
use filemar_view::rows::{self, Click, ColumnWidth, Header, HeaderUse, ListColumns, ListKind};
use gpui::Context;

impl FileList {
    /// What decides the list's columns besides the folder's look: what its items are (a search's hits first, else
    /// by the shown place), whether the folder syncs with a cloud and whether the two lists are compared.
    pub(super) fn list_columns(&self) -> ListColumns {
        let kind = match (self.search_scope(), self.core.place()) {
            (Some(scope), _) => ListKind::Search { full_text: scope.is_contents() },
            (None, Some(Place::Trash)) => ListKind::Trash,
            (None, Some(Place::Tag(_))) => ListKind::Tagged,
            (None, Some(Place::Compare(_))) => ListKind::Compare { checksums: self.has_checksums() },
            (None, _) => ListKind::Folder,
        };
        ListColumns { kind, cloud: self.annotations.places().is_cloud(), comparing: self.is_comparing() }
    }

    /// The columns "Sort by" offers, in header order: the ones the details view shows for this list (also while
    /// another view is shown), and the column the list is sorted by when it is not among them.
    pub(crate) fn sort_columns(&self) -> Vec<ColumnId> {
        let registry = crate::app::columns::registry();
        let classic = self.classic_look();
        let mut columns: Vec<ColumnId> =
            registry.shown(&classic.columns, self.list_columns()).iter().map(|spec| spec.id).collect();
        let key = self.sort().key;
        if !columns.contains(&key) && registry.get(key).is_some() {
            columns.push(key);
        }
        columns
    }

    /// Whether the list can sort by column `c`: one this version describes, placed so that this list may show it.
    pub(crate) fn can_sort_by(&self, c: ColumnId) -> bool {
        crate::app::columns::registry().get(c).is_some_and(|spec| spec.placement.applies(self.list_columns()))
    }

    /// Whether the list is sorted by a column that needs any of `needs` (it sorts again when they arrive).
    pub(in crate::list) fn sorted_by_needing(&self, needs: Needs) -> bool {
        order::column(crate::app::columns::registry(), self.sort().key).needs.any(needs)
    }

    /// Primary press on the header at window position `p`; returns whether the header took it.
    pub(super) fn header_down(&mut self, views: &mut ViewStates, p: V2, click: Click, cx: &mut Context<Self>) -> bool {
        let Some(header) = self.header_shown(views) else { return false };
        let used = header.press(p, click);
        self.header_used(views, used, cx)
    }

    /// Where the column header is drawn (window coordinates).
    pub(crate) fn header_rect(&self) -> Rect {
        self.core.header_rect()
    }

    /// Right press on the header: the column menu.
    pub(super) fn header_menu(&mut self, views: &mut ViewStates, p: V2, cx: &mut Context<Self>) -> bool {
        if !self.header_shown(views).is_some_and(|h| h.menu_at(p)) {
            return false;
        }
        cx.emit(ListEvent::ColumnMenu(p.to_point()));
        true
    }

    /// Pointer moved with the primary button down; returns whether the header has the pointer.
    pub(super) fn header_drag(&mut self, views: &mut ViewStates, p: V2, cx: &mut Context<Self>) -> bool {
        let Some(header) = self.header_shown(views) else { return false };
        let used = header.drag(p);
        self.header_used(views, used, cx)
    }

    /// Primary release; returns whether the header had the pointer.
    pub(super) fn header_up(&mut self, views: &mut ViewStates, p: V2, cx: &mut Context<Self>) -> bool {
        let Some(header) = self.header_shown(views) else { return false };
        let used = header.release(p);
        self.header_used(views, used, cx)
    }

    /// The details view's header while it is shown (in the other views its last bar is stale).
    pub(super) fn header_shown<'v>(&self, views: &'v mut ViewStates) -> Option<&'v mut Header> {
        self.shows_columns().then_some(&mut views.classic.header)
    }

    /// Runs what the header answered; returns whether it took the pointer event.
    fn header_used(&mut self, views: &mut ViewStates, used: HeaderUse, cx: &mut Context<Self>) -> bool {
        match used {
            HeaderUse::Ignored => return false,
            HeaderUse::Taken => {}
            HeaderUse::Repaint => cx.notify(),
            HeaderUse::ResetWidth(c) => {
                self.edit_classic_look(views, cx, |l| l.widths.remove(c));
                cx.notify();
            }
            HeaderUse::SaveWidths(changed) => self.edit_classic_look(views, cx, |l| {
                for ColumnWidth { column, width } in changed {
                    l.widths.set(column, width);
                }
            }),
            HeaderUse::Sort(key) => {
                let start = order::column(crate::app::columns::registry(), key).sort_start;
                self.sort_by_user(views, self.core.shown().sort().clicked(key, start), cx);
            }
            HeaderUse::Move { column, slot } => {
                let shown = views.classic.header.cols.clone();
                self.edit_classic_look(views, cx, |l| rows::reorder(&mut l.columns, &shown, column, slot));
                cx.notify();
            }
        }
        true
    }
}
