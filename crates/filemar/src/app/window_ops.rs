//! Window operations of one window: closing it (the last one quits; others go to the closed windows for "Reopen
//! closed window"), full screen modes, and tabs leaving the window – dragged onto another window or out into a new
//! one, or every tab merging into another window.

use super::Root;
use crate::shared::Shared;
use crate::windows::{self, TabBundle, Windows};
use filemar_core::session::MAX_CLOSED_WINDOWS;
use gpui::{BorrowAppContext as _, Context, Pixels, Point, Window, point, px};

impl Root {
    /// The window is asked to close (caption button, Alt+F4, the window manager): returns whether it may close now.
    /// The last window quits the app (asking first while file operations run) – or goes into the tray when filemar
    /// keeps running in the background.
    pub(super) fn close_requested(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if Windows::get(cx).list.len() <= 1 {
            if crate::runner::runs_in_background(cx) {
                self.hide_to_tray(window, cx);
            } else {
                self.request_exit(window, cx);
            }
            return false;
        }
        let mut closed = self.window_session(cx);
        closed.closed_at = Some(chrono::Utc::now().timestamp());
        cx.update_global::<Shared, _>(|s, _| {
            let list = &mut s.session.closed_windows;
            list.push(closed);
            let excess = list.len().saturating_sub(MAX_CLOSED_WINDOWS);
            list.drain(..excess);
            s.session_dirty = true;
        });
        windows::forget(&self.id, cx);
        windows::session::schedule_save(cx);
        true
    }

    /// Closes the window like its close button.
    pub fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_requested(window, cx) {
            window.remove_window();
        }
    }

    /// F11: full screen on or off (always with the tab bar).
    pub(super) fn toggle_full_screen(&mut self, window: &mut Window) {
        self.chrome.tab_only = false;
        window.toggle_fullscreen();
    }

    /// Shift+F11: window → full screen with the tab bar → full screen with the current tab only → window.
    pub(super) fn cycle_full_screen(&mut self, window: &mut Window) {
        if !window.is_fullscreen() {
            self.chrome.tab_only = false;
            window.toggle_fullscreen();
        } else if !self.chrome.tab_only {
            self.chrome.tab_only = true;
            self.chrome.nav.end_edit();
            self.chrome.sidebar.focus = None;
        } else {
            self.chrome.tab_only = false;
            window.toggle_fullscreen();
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

    /// A tab drag outside the bar moved to `pointer`: the window under it shows where the tabs would land; outside
    /// this process' windows, the window of another filemar process under it does.
    pub(super) fn detached_hover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hover = self.tabs.detached_drag();
        let target = hover.and_then(|(p, n)| {
            let (handle, x) = Windows::get(cx).window_at(Self::to_screen(window, p), &self.id)?;
            Some((handle, x, n))
        });
        let known = Self::positions_known(cx);
        let screen = hover.filter(|_| target.is_none() && known).map(|(p, _)| screen_xy(Self::to_screen(window, p)));
        crate::runner::hover_peer(screen, hover.map_or(1, |(_, n)| n), cx);
        let previous = self.chrome.hover_target.take();
        if let Some(old) = previous.filter(|old| target.as_ref().is_none_or(|(h, _, _)| h != old)) {
            cx.defer(move |cx| {
                let _ = old.update(cx, |root, _, cx| root.tab_hover(None, cx));
            });
        }
        if let Some((handle, x, n)) = target {
            self.chrome.hover_target = Some(handle);
            cx.defer(move |cx| {
                let _ = handle.update(cx, |root, _, cx| root.tab_hover(Some((x, n)), cx));
            });
        }
    }

    /// Tabs `ids` were dragged out and released at `pointer`: they move to the window under the pointer, or to a
    /// new window there.
    pub(super) fn detach_tabs(
        &mut self,
        ids: Vec<u64>,
        pointer: Point<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.chrome.hover_target = None;
        let screen = Self::to_screen(window, pointer);
        let known = Self::positions_known(cx);
        let target = Windows::get(cx).window_at(screen, &self.id);
        let bundle = self.take_moving(&ids, cx);
        match target {
            Some((handle, x)) => windows::open::give_tabs(handle, bundle, Some(x), cx),
            None => {
                // Over a window of another filemar process: it takes them.
                let Some(bundle) = crate::runner::drop_on_peer(known.then(|| screen_xy(screen)), bundle, cx) else {
                    return self.activate_tab(self.tabs.active, window, cx);
                };
                let at = known.then(|| point(screen.x - px(80.0), screen.y - px(16.0)));
                let id = self.id.clone();
                cx.defer(move |cx| windows::open_bundle(bundle, Some(&id), at, cx));
            }
        }
        self.activate_tab(self.tabs.active, window, cx);
    }

    /// Every tab was dragged out and released at `pointer`: they join the window under the pointer and this window
    /// closes (nothing happens without a window there).
    pub(super) fn merge_at(&mut self, pointer: Point<f32>, window: &mut Window, cx: &mut Context<Self>) {
        self.chrome.hover_target = None;
        let screen = Self::to_screen(window, pointer);
        if let Some((handle, x)) = Windows::get(cx).window_at(screen, &self.id) {
            self.merge_into(handle, Some(x), window, cx);
        } else if Self::positions_known(cx) && crate::runner::peer_at(screen_xy(screen), cx).is_some() {
            // Every tab moves to another process' window: this window closes.
            let bundle = self.take_all_moving(cx);
            if let Some(bundle) = crate::runner::drop_on_peer(Some(screen_xy(screen)), bundle, cx) {
                cx.defer(move |cx| windows::open_bundle(bundle, None, None, cx));
            }
            windows::forget(&self.id, cx);
            window.remove_window();
        }
    }

    /// Moves every tab to window `target` and closes this window (it does not go to the closed windows).
    pub(super) fn merge_into(
        &mut self,
        target: gpui::WindowHandle<Root>,
        x: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bundle: TabBundle = self.take_all_moving(cx);
        windows::open::give_tabs(target, bundle, x, cx);
        windows::forget(&self.id, cx);
        window.remove_window();
    }

    /// Moves the tabs `ids` to the window with session id `target` – a window of this process or of another
    /// filemar process (`<pid>/<session id>`) – at its x `x` (`None`: at the end), or to a new window if it is
    /// gone. Tabs that closed meanwhile are left out.
    pub(crate) fn give_tabs_to(
        &mut self,
        ids: Vec<u64>,
        target: &str,
        x: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids: Vec<u64> = ids.into_iter().filter(|&id| self.tabs.position_of(id).is_some()).collect();
        if ids.is_empty() {
            return;
        }
        // Taken by a drop while the system still carries their drag (Wayland): that drag is over.
        if self.tabs.bar.drag.take().is_some() {
            self.clear_hover_target(cx);
        }
        let handle = Windows::get(cx).handle_of(target);
        let all = ids.len() >= self.tabs.tabs.len();
        match handle {
            Some(handle) if all => self.merge_into(handle, x, window, cx),
            Some(handle) => {
                let bundle = self.take_moving(&ids, cx);
                windows::open::give_tabs(handle, bundle, x, cx);
                self.activate_tab(self.tabs.active, window, cx);
            }
            None if crate::runner::peer_of(target, cx).is_some() => {
                let bundle = if all { self.take_all_moving(cx) } else { self.take_moving(&ids, cx) };
                if let Some(bundle) = crate::runner::give_to_peer(target, bundle, x, cx) {
                    let id = self.id.clone();
                    cx.defer(move |cx| windows::open_bundle(bundle, Some(&id), None, cx));
                }
                if all {
                    windows::forget(&self.id, cx);
                    window.remove_window();
                } else {
                    self.activate_tab(self.tabs.active, window, cx);
                }
            }
            None => self.move_to_new_window(ids, window, cx),
        }
    }

    /// Moves the tabs `ids` into a new window next to this one.
    pub(super) fn move_to_new_window(&mut self, ids: Vec<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if ids.len() >= self.tabs.tabs.len() {
            return;
        }
        let bundle = self.take_moving(&ids, cx);
        let id = self.id.clone();
        cx.defer(move |cx| windows::open_bundle(bundle, Some(&id), None, cx));
        self.activate_tab(self.tabs.active, window, cx);
    }

    /// Opens `path` in a new window next to this one.
    pub(super) fn open_new_window(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let bundle = TabBundle::single(path);
        let id = self.id.clone();
        cx.defer(move |cx| windows::open_bundle(bundle, Some(&id), None, cx));
    }
}

/// A screen point as the coordinates other filemar processes understand (logical pixels).
fn screen_xy(p: Point<Pixels>) -> (f32, f32) {
    (f32::from(p.x), f32::from(p.y))
}
