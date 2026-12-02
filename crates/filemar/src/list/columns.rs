//! The list's side of the column header ([`filemar_view::rows::Header`]): it runs what the header answers to the pointer
//! (saves widths and the columns' order in the folder's look, sorts) and builds the column menu (right click on the
//! header: [`ListEvent::ColumnMenu`] with [`FileList::column_menu_entries`]).

use super::{FileList, ListEvent};
use crate::list::view_states::ViewStates;
use filemar_core::settings::ModeId;
use filemar_ui_base::geom::V2;
use filemar_view::rows::{self, Header, HeaderUse};
use gpui::Context;

impl FileList {
    /// Primary press on the header at window position `p` (`clicks`: 2 for a double click); returns whether the
    /// header took it.
    pub(super) fn header_down(&mut self, views: &mut ViewStates, p: V2, clicks: usize, cx: &mut Context<Self>) -> bool {
        let Some(header) = self.header_shown(views) else { return false };
        let used = header.press(p, clicks);
        self.header_used(views, used, cx)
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
        (self.core.mode() == ModeId::DETAILS).then_some(&mut views.classic.header)
    }

    /// Runs what the header answered; returns whether it took the pointer event.
    fn header_used(&mut self, views: &mut ViewStates, used: HeaderUse, cx: &mut Context<Self>) -> bool {
        match used {
            HeaderUse::Ignored => return false,
            HeaderUse::Taken => {}
            HeaderUse::Repaint => cx.notify(),
            HeaderUse::ResetWidth(c) => {
                self.edit_classic_look(views, cx, |l| _ = l.widths.remove(c.id()));
                cx.notify();
            }
            HeaderUse::SaveWidths(changed) => self.edit_classic_look(views, cx, |l| {
                for (c, w) in changed {
                    match l.widths.get_mut(c.id()) {
                        Some(saved) => *saved = w,
                        None => _ = l.widths.insert(c.id().to_owned(), w),
                    }
                }
            }),
            HeaderUse::Sort(key) => self.sort_by_user(views, self.core.shown().sort().clicked(key), cx),
            HeaderUse::Move { column, slot } => {
                let shown = views.classic.header.cols.clone();
                self.edit_classic_look(views, cx, |l| rows::reorder(&mut l.columns, &shown, column, slot));
                cx.notify();
            }
        }
        true
    }
}
