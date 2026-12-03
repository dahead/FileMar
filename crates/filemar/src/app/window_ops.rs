//! Tabs leaving and arriving: dragged onto another window or out into a new one, every tab merging into another
//! window, tabs given to another window or process, dropped onto this one, and a folder opened from outside; the tab
//! drag's moves and end. A part of the workspace, lent out by
//! `Workspace::moves` over the tabs, their views and the splitter (it changes the tabs and parks or adopts their
//! shells); the frame's hover target and closing the window go back as requests. The process level reaches it
//! through the `Root` entries at the end.

use super::Root;
use super::part::{WinCx, WindowRequest};
use super::split::SplitUi;
use super::tab_views::TabViews;
use super::terminal_actions::Shells;
use super::workspace;
use crate::tabs::Tabs;
use crate::tabs::{TabId, TabScope};
use crate::window_list::{self, TabBundle, Windows};
use crate::window_ref::WindowRef;
use gpui::{Context, Pixels, Point, Window, point, px};
use std::path::PathBuf;

/// Tabs leaving and arriving, over the workspace's tabs, their views and the splitter (a tab dropped on an edge of
/// the list area pairs).
pub(super) struct TabMoves<'a> {
    pub(super) tabs: &'a mut Tabs,
    views: &'a mut TabViews,
    pub(super) split: &'a mut SplitUi,
}

impl<'a> TabMoves<'a> {
    pub(super) fn new(tabs: &'a mut Tabs, views: &'a mut TabViews, split: &'a mut SplitUi) -> Self {
        Self { tabs, views, split }
    }

    /// Shows tab `index` (see [`TabViews::activate`]).
    pub(super) fn activate(&mut self, index: usize, wcx: &mut WinCx<'_, '_>) {
        self.views.activate(self.tabs, index, wcx);
    }

    /// A folder opened from outside (command line, another instance): activates the tab showing it, or opens one
    /// at the end, and selects `select` once the folder is read (a filter in that tab is cleared, so it shows).
    pub(super) fn show_from_outside(&mut self, folder: PathBuf, select: Option<String>, wcx: &mut WinCx<'_, '_>) {
        let case = filemar_platform::current().path_case();
        let cx = &*wcx.cx;
        let showing = self.tabs.strip().tabs().iter().position(|t| {
            let shown = t.content().list().map_or(t.path().to_path_buf(), |l| l.read(cx).folder().to_path_buf());
            t.shows_folder() && case.same_path(&shown, &folder)
        });
        let Some(index) = showing else {
            let end = self.tabs.strip().tabs().len();
            let index = self.tabs.open(folder, Some(end), None, true);
            self.tabs.strip_mut().tab_mut(index).content_mut().set_pending_select(select);
            return self.activate(index, wcx);
        };
        let pane = self.tabs.strip().tabs()[index].content().pane().cloned();
        match pane {
            Some(pane) => pane.update(wcx.cx, |p, cx| p.show_from_outside(folder, select, cx)),
            None => self.tabs.strip_mut().tab_mut(index).content_mut().set_pending_select(select),
        }
        self.activate(index, wcx);
    }

    /// Tabs dropped onto this window (from another window) at window x `x`, or added at the end.
    pub(super) fn receive_tabs(&mut self, bundle: TabBundle, x: Option<f32>, wcx: &mut WinCx<'_, '_>) {
        self.tabs.bar_mut().set_incoming(None);
        let len = self.tabs.strip().tabs().len();
        let at = x.map_or(len, |x| self.tabs.bar().tab_index_at(len, x));
        let ids = self.tabs.insert_bundle(bundle, at);
        // Shells of the tabs were parked by the window they come from.
        Shells::new(self.tabs, self.views).restore_terminals(TabScope::Only(&ids), wcx);
        self.activate(self.tabs.strip().active(), wcx);
    }

    /// Tabs from another window hover over this window's bar at x `x` (`None`: they left or landed).
    pub(super) fn tab_hover(&mut self, hover: Option<(f32, usize)>, wcx: &mut WinCx<'_, '_>) {
        if self.tabs.bar_mut().set_incoming(hover) {
            wcx.request(WindowRequest::Notify);
        }
    }

    /// A tab drag outside the bar moved to `pointer`: the window under it shows where the tabs would land; outside
    /// this process' windows, the window of another filemar process under it does.
    pub(super) fn detached_hover(&mut self, wcx: &mut WinCx<'_, '_>) {
        let hover = self.tabs.bar().detached_drag();
        let target = hover.and_then(|(p, n)| {
            let (handle, x) = Windows::get(wcx.cx).window_at(to_screen(wcx.window, p), Some(wcx.read.id()))?;
            Some((handle.downcast::<Root>()?, x, n))
        });
        let known = positions_known(wcx.cx);
        let screen = hover.filter(|_| target.is_none() && known).map(|(p, _)| screen_xy(to_screen(wcx.window, p)));
        window_list::process(wcx.cx).hover_peer(screen, hover.map_or(1, |(_, n)| n), wcx.cx);
        wcx.request(WindowRequest::HoverTarget(target));
    }

    /// Tabs `ids` were dragged out and released at `pointer`: they move to the window under the pointer, or to a
    /// new window there.
    pub(super) fn detach_tabs(&mut self, ids: Vec<TabId>, pointer: Point<f32>, wcx: &mut WinCx<'_, '_>) {
        wcx.request(WindowRequest::ForgetHoverTarget);
        let screen = to_screen(wcx.window, pointer);
        let known = positions_known(wcx.cx);
        let target = Windows::get(wcx.cx).window_at(screen, Some(wcx.read.id()));
        let bundle = self.take_moving(&ids, wcx);
        match target {
            Some((handle, x)) => window_list::process(wcx.cx).give_tabs(handle, bundle, Some(x), wcx.cx),
            None => {
                // Over a window of another filemar process: it takes them.
                let Some(bundle) =
                    window_list::process(wcx.cx).drop_on_peer(known.then(|| screen_xy(screen)), bundle, wcx.cx)
                else {
                    return self.activate(self.tabs.strip().active(), wcx);
                };
                let at = known.then(|| point(screen.x - px(80.0), screen.y - px(16.0)));
                let id = wcx.read.id().to_owned();
                wcx.cx.defer(move |cx| window_list::process(cx).open_bundle(bundle, Some(&id), at, cx));
            }
        }
        self.activate(self.tabs.strip().active(), wcx);
    }

    /// Every tab was dragged out and released at `pointer`: they join the window under the pointer and this window
    /// closes (nothing happens without a window there).
    pub(super) fn merge_at(&mut self, pointer: Point<f32>, wcx: &mut WinCx<'_, '_>) {
        wcx.request(WindowRequest::ForgetHoverTarget);
        let screen = to_screen(wcx.window, pointer);
        let target = Windows::get(wcx.cx).window_at(screen, Some(wcx.read.id()));
        if let Some((handle, x)) = target.and_then(|(h, x)| Some((h.downcast::<Root>()?, x))) {
            self.merge_into(handle, Some(x), wcx);
        } else if positions_known(wcx.cx) && window_list::process(wcx.cx).peer_at(screen_xy(screen), wcx.cx).is_some() {
            // Every tab moves to another process' window: this window closes.
            let bundle = self.take_all_moving(wcx);
            if let Some(bundle) = window_list::process(wcx.cx).drop_on_peer(Some(screen_xy(screen)), bundle, wcx.cx) {
                wcx.cx.defer(move |cx| window_list::process(cx).open_bundle(bundle, None, None, cx));
            }
            window_list::forget(wcx.read.id(), wcx.cx);
            wcx.request(WindowRequest::RemoveWindow);
        }
    }

    /// Moves every tab to window `target` and closes this window (it does not go to the closed windows).
    fn merge_into(&mut self, target: gpui::WindowHandle<Root>, x: Option<f32>, wcx: &mut WinCx<'_, '_>) {
        let bundle = self.take_all_moving(wcx);
        window_list::process(wcx.cx).give_tabs(target.into(), bundle, x, wcx.cx);
        window_list::forget(wcx.read.id(), wcx.cx);
        wcx.request(WindowRequest::RemoveWindow);
    }

    /// Moves the tabs `ids` to window `target` – a window of this process or of another filemar process – at its x
    /// `x` (`None`: at the end), or to a new window if it is gone. Tabs that closed meanwhile are left out.
    pub(super) fn give_tabs_to(
        &mut self,
        ids: Vec<TabId>,
        target: &WindowRef,
        x: Option<f32>,
        wcx: &mut WinCx<'_, '_>,
    ) {
        let ids: Vec<TabId> = ids.into_iter().filter(|&id| self.tabs.strip().position_of(id).is_some()).collect();
        if ids.is_empty() {
            return;
        }
        // Taken by a drop while the system still carries their drag (Wayland): that drag is over.
        if self.tabs.bar_mut().take_drag().is_some() {
            wcx.request(WindowRequest::ClearHoverTarget);
        }
        let handle =
            target.own_id().and_then(|id| Windows::get(wcx.cx).handle_of(id)).and_then(|h| h.downcast::<Root>());
        let all = ids.len() >= self.tabs.strip().tabs().len();
        match handle {
            Some(handle) if all => self.merge_into(handle, x, wcx),
            Some(handle) => {
                let bundle = self.take_moving(&ids, wcx);
                window_list::process(wcx.cx).give_tabs(handle.into(), bundle, x, wcx.cx);
                self.activate(self.tabs.strip().active(), wcx);
            }
            None if window_list::process(wcx.cx).peer_of(target, wcx.cx).is_some() => {
                let bundle = if all { self.take_all_moving(wcx) } else { self.take_moving(&ids, wcx) };
                if let Some(bundle) = window_list::process(wcx.cx).give_to_peer(target, bundle, x, wcx.cx) {
                    let id = wcx.read.id().to_owned();
                    wcx.cx.defer(move |cx| window_list::process(cx).open_bundle(bundle, Some(&id), None, cx));
                }
                if all {
                    window_list::forget(wcx.read.id(), wcx.cx);
                    wcx.request(WindowRequest::RemoveWindow);
                } else {
                    self.activate(self.tabs.strip().active(), wcx);
                }
            }
            None => self.move_to_new_window(ids, wcx),
        }
    }

    /// Moves the tabs `ids` into a new window next to this one.
    pub(super) fn move_to_new_window(&mut self, ids: Vec<TabId>, wcx: &mut WinCx<'_, '_>) {
        if ids.len() >= self.tabs.strip().tabs().len() {
            return;
        }
        let bundle = self.take_moving(&ids, wcx);
        let id = wcx.read.id().to_owned();
        wcx.cx.defer(move |cx| window_list::process(cx).open_bundle(bundle, Some(&id), None, cx));
        self.activate(self.tabs.strip().active(), wcx);
    }

    /// Parks the running shells of the tabs in `scope` with the tabs, so the bundle made of them carries the shells
    /// to the window receiving it (a tab without shells gets its saved terminals cleared).
    fn park_shells(&mut self, scope: TabScope<'_>, wcx: &mut WinCx<'_, '_>) {
        for tab in self.tabs.strip_mut().tabs_mut() {
            if !scope.has(tab.id()) {
                continue;
            }
            let mut saved = std::mem::take(tab.saved_mut());
            let parked = tab.terms_mut().park(&mut saved, wcx.cx);
            *tab.saved_mut() = saved;
            tab.set_parked(parked);
        }
    }

    /// Removes the tabs `ids` as a bundle for another window, their shells parked.
    fn take_moving(&mut self, ids: &[TabId], wcx: &mut WinCx<'_, '_>) -> TabBundle {
        self.park_shells(TabScope::Only(ids), wcx);
        self.tabs.take_bundle(ids)
    }

    /// Every tab as a bundle for another window (this window closes), their shells parked.
    pub(super) fn take_all_moving(&mut self, wcx: &mut WinCx<'_, '_>) -> TabBundle {
        self.park_shells(TabScope::All, wcx);
        crate::tabs::session::bundle(self.tabs)
    }
}

impl Root {
    /// The process level gives tabs `ids` of this window to the window `target` (see [`TabMoves::give_tabs_to`]).
    pub(crate) fn give_tabs_to(
        &mut self,
        ids: Vec<TabId>,
        target: &WindowRef,
        x: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_part(workspace::at, window, cx, |w, wcx| w.moves().give_tabs_to(ids, target, x, wcx));
    }

    /// Another window drops tabs onto this one (see [`TabMoves::receive_tabs`]).
    pub(crate) fn receive_tabs(
        &mut self,
        bundle: TabBundle,
        x: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_part(workspace::at, window, cx, |w, wcx| w.moves().receive_tabs(bundle, x, wcx));
    }

    /// Tabs of another window hover over this window's bar (see [`TabMoves::tab_hover`]).
    pub(crate) fn tab_hover(&mut self, hover: Option<(f32, usize)>, window: &mut Window, cx: &mut Context<Self>) {
        self.with_part(workspace::at, window, cx, |w, wcx| w.moves().tab_hover(hover, wcx));
    }

    /// A folder opened from outside (see [`TabMoves::show_from_outside`]).
    pub(crate) fn show_from_outside(
        &mut self,
        folder: PathBuf,
        select: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_part(workspace::at, window, cx, |w, wcx| w.moves().show_from_outside(folder, select, wcx));
    }
}

/// A window point as a screen point (logical pixels).
fn to_screen(window: &Window, p: Point<f32>) -> Point<Pixels> {
    let origin = window.bounds().origin;
    point(origin.x + px(p.x), origin.y + px(p.y))
}

/// Whether window positions are known (not on Wayland).
fn positions_known(cx: &gpui::App) -> bool {
    Windows::get(cx).positions_known
}

/// A screen point as the coordinates other filemar processes understand (logical pixels).
fn screen_xy(p: Point<Pixels>) -> (f32, f32) {
    (f32::from(p.x), f32::from(p.y))
}
