//! The workspace's tab views: each shown tab's file list or jobs view, made the first time the tab is shown (restored
//! tabs load lazily), the subscriptions to the lists, the keyboard for a view a tab swapped in, and the saved
//! searches' renames that tabs not shown yet follow. A part of the workspace: it works on the tabs the workspace
//! hands it.

use super::part::{OwnTabs, WinCx, WindowRequest};
use crate::list::{ListEvent, ListPane};
use crate::tabs::TabId;
use crate::tabs::Tabs;
use filemar_fs::path::Place;
use gpui::{AppContext as _, Subscription};

#[derive(Default)]
pub(super) struct TabViews {
    /// Subscriptions to the tabs' lists, by tab id.
    list_subs: Vec<(TabId, Subscription)>,
    /// The active tab swapped its list for the jobs view or back: the new one takes the focus once it exists.
    refocus: bool,
}

impl TabViews {
    /// Shows tab `index`, creating its view on first show; it takes the keyboard.
    pub(super) fn activate(&mut self, tabs: &mut Tabs, index: usize, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        tabs.strip_mut().activate(index);
        self.ensure(tabs, wcx);
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
    }

    /// Creates the views of the active tab and its other half when they are shown for the first time; the new one
    /// takes the keyboard when the active tab swapped its view.
    pub(super) fn ensure(&mut self, tabs: &mut Tabs, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        self.ensure_view(tabs, tabs.strip().active(), wcx);
        if let Some(other) = tabs.other_half() {
            self.ensure_view(tabs, other, wcx);
        }
        if std::mem::take(&mut self.refocus) {
            wcx.request(WindowRequest::FocusList);
        }
    }

    fn ensure_view(&mut self, tabs: &mut Tabs, index: usize, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let tab = tabs.strip_mut().tab_mut(index);
        // Shell tabs have no file list; the jobs view has its own view.
        if tab.is_jobs() {
            if tab.content().jobs().is_none() {
                tab.content_mut().set_jobs(wcx.cx.new(crate::jobs::JobsView::new));
            }
            return;
        }
        if tab.content().list().is_some() || tab.terms().shell_tab() {
            return;
        }
        let place = tab.place().clone();
        let id = tab.id();
        // An item to select once the folder is read (a folder opened from outside with `/select,`).
        let select = tab.content_mut().take_pending_select();
        // The look the tab had (restored, duplicated); a new tab starts with the defaults.
        let look = tab.look().cloned();
        let pane = ListPane::make(&super::view_host::HOST, wcx.cx, |pane, cx| {
            if let Some(look) = look {
                pane.set_tab_look(look, cx);
            }
            pane.show_folder(place, cx);
            pane.list().update(cx, |l, _| l.reselect_names(select.into_iter().collect()));
        });
        let list = pane.read(wcx.cx).list().clone();
        let sub = wcx.cx.subscribe_in(&list, wcx.window, move |root, _, event: &ListEvent, window, cx| {
            root.list_event(id, event, window, cx)
        });
        let observe = super::parts::observe_list(&pane, wcx.cx);
        self.list_subs.push((id, sub));
        self.list_subs.push((id, observe));
        tabs.strip_mut().tab_mut(index).content_mut().set_list(list, pane);
    }

    /// Before each frame: the shown tabs get their views, the subscriptions of closed tabs go.
    pub(super) fn before_frame(&mut self, tabs: &mut Tabs, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        self.ensure(tabs, wcx);
        let open = tabs.strip().tabs();
        self.list_subs.retain(|(id, _)| open.iter().any(|t| t.id() == *id));
    }

    /// Tab `index` shows `place` from scratch: its list or jobs view goes, the right one is made before the next
    /// frame ([`TabViews::ensure`]).
    pub(super) fn show_in_tab(&mut self, tabs: &mut Tabs, index: usize, place: Place) {
        let tab = tabs.strip_mut().tab_mut(index);
        let id = tab.id();
        tab.set_place(place);
        tab.content_mut().clear_views();
        self.list_subs.retain(|(tab, _)| *tab != id);
        self.refocus |= index == tabs.strip().active();
    }
}
