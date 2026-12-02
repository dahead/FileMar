//! The window part that links the window to the process: its session id (other windows and processes name it by
//! that), the subscriptions to the window's close, moves and activation, the window's entry in the registry and its
//! state for the session file, and the commands that open, close or leave windows (New window, Open in new window,
//! Reopen closed window, Close window, Exit; going into the tray). Moving tabs between windows is the workspace's.

use super::Root;
use super::dialog::Ask;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::window_link;
use super::workspace;
use crate::app_state::session_store::SessionStore;
use crate::commands::Cmd;
use crate::window_list::{self, TabBundle, WindowInfo, Windows};
use filemar_core::session::{MAX_CLOSED_WINDOWS, WindowId, WindowSession};
use gpui::{App, AppContext as _, Context, Subscription, Window};
use std::path::{Path, PathBuf};

pub(super) struct WindowLink {
    /// The window's session id.
    id: WindowId,
    /// Drops the popups when the window closes (`Root::window_closed`).
    closed: Option<Subscription>,
    /// The window's moves and resizes, its activation (`Root::init_chrome`).
    observers: Vec<Subscription>,
}

impl WindowLink {
    /// The link of a window with session id `id` (a new id when it is empty).
    pub(super) fn new(id: WindowId) -> Self {
        let id = if id.is_empty() { WindowId::new() } else { id };
        WindowLink { id, closed: None, observers: Vec::new() }
    }

    pub(super) fn id(&self) -> &WindowId {
        &self.id
    }

    pub(super) fn set_closed(&mut self, closed: Option<Subscription>) {
        self.closed = closed;
    }

    pub(super) fn set_observers(&mut self, observers: Vec<Subscription>) {
        self.observers = observers;
    }

    /// Opens a new window showing `path`, placed after this one.
    fn open_new_window(&self, path: &Path, cx: &mut App) {
        let bundle = TabBundle::single(path);
        let id = self.id.clone();
        cx.defer(move |cx| window_list::process(cx).open_bundle(bundle, Some(&id), None, cx));
    }

    /// Refreshes this window's entry in the registry.
    pub(super) fn publish(&self, wcx: &mut WinCx<'_, '_>) {
        let tabs = wcx.read.tabs();
        let info = WindowInfo {
            id: self.id.clone(),
            title: tabs.strip().active_tab().title(wcx.cx).into_owned(),
            tabs: tabs.strip().tabs().len(),
            groups: tabs.places().group_infos(),
            handle: wcx.window.window_handle(),
            bounds: wcx.window.bounds(),
        };
        window_list::publish(info, wcx.cx);
    }

    /// The window's state for the session file.
    pub(super) fn session(&self, read: WinRead<'_>, cx: &App) -> WindowSession {
        self.session_of(read.live_bundle(cx), read)
    }

    /// The window's state with the tabs of `bundle`.
    fn session_of(&self, bundle: TabBundle, read: WinRead<'_>) -> WindowSession {
        let (geometry, sidebar_width) = read.layout();
        WindowSession {
            id: self.id.clone(),
            tabs: bundle.tabs,
            groups: bundle.groups,
            active_tab: bundle.active,
            geometry,
            sidebar_width,
            closed_at: None,
        }
    }

    /// The window is asked to close (caption button, Alt+F4, the window manager): returns whether it may close now.
    /// The last window quits the app (asking first while file operations run) – or goes into the tray when filemar
    /// keeps running in the background.
    pub(super) fn close_requested(&mut self, wcx: &mut WinCx<'_, '_>) -> bool {
        if Windows::get(wcx.cx).list.len() <= 1 {
            if window_list::process(wcx.cx).runs_in_background(wcx.cx) {
                // The workspace parks every tab's shells, then the window's state goes to the process.
                wcx.later(workspace::at, |w, wcx| {
                    let bundle = w.moves().take_all_moving(wcx);
                    wcx.later(window_link::at, move |l, wcx| l.hide_to_tray(bundle, wcx));
                });
            } else {
                self.request_exit(wcx);
            }
            return false;
        }
        let mut closed = self.session(wcx.read, wcx.cx);
        closed.closed_at = Some(chrono::Utc::now().timestamp());
        SessionStore::change(wcx.cx, |s| {
            let list = &mut s.closed_windows;
            list.push(closed);
            let excess = list.len().saturating_sub(MAX_CLOSED_WINDOWS);
            list.drain(..excess);
        });
        window_list::forget(&self.id, wcx.cx);
        window_list::schedule_save(wcx.cx);
        true
    }

    /// Closes the window like its close button.
    pub(super) fn close(&mut self, wcx: &mut WinCx<'_, '_>) {
        if self.close_requested(wcx) {
            wcx.request(WindowRequest::RemoveWindow);
        }
    }

    /// The user wants to quit (menu, shortcut, last window closed): quits, or asks first while file operations run
    /// ("Quit when finished" or "Cancel and quit").
    pub(super) fn request_exit(&mut self, wcx: &mut WinCx<'_, '_>) {
        let running = crate::ops::Operations::get(wcx.cx).tasks().active_count();
        let process = window_list::process(wcx.cx);
        if running == 0 {
            process.quit(wcx.cx);
            return;
        }
        let confirm = wcx.cx.new(|cx| crate::dialogs::confirm::Confirm::exit_while_busy(running, cx));
        let ask = Ask::confirm(confirm, window_link::at, move |_, answer, wcx| match answer {
            0 => process.exit_when_done(wcx.cx),
            1 => process.cancel_and_quit(wcx.cx),
            _ => {}
        });
        wcx.request(WindowRequest::Dialog(ask));
    }

    /// The window goes into the tray with `bundle`, its tabs with their shells parked: it closes with its state kept
    /// and opens again from there.
    pub(super) fn hide_to_tray(&mut self, mut bundle: TabBundle, wcx: &mut WinCx<'_, '_>) {
        let here = std::mem::take(&mut bundle.here);
        let session = self.session_of(bundle, wcx.read);
        window_list::process(wcx.cx).hide_window(session, here, &self.id, wcx.cx);
        wcx.request(WindowRequest::RemoveWindow);
    }
}

impl CommandTarget for WindowLink {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        match cmd {
            Cmd::NewWindow => {
                let path = wcx.read.tabs().strip().active_tab().path().to_path_buf();
                self.open_new_window(&path, wcx.cx);
            }
            // The selected folders each in a new window, else the shown folder.
            Cmd::OpenInNewWindow => {
                let mut folders = wcx.read.target_folders(wcx.cx);
                if folders.is_empty() && wcx.read.pane_row().is_none() {
                    folders.push(PathBuf::from(wcx.read.tabs().strip().active_tab().path()));
                }
                for folder in folders {
                    self.open_new_window(&folder, wcx.cx);
                }
            }
            Cmd::ReopenClosedWindow => wcx.cx.defer(|cx| window_list::process(cx).reopen_closed(cx)),
            Cmd::CloseWindow => self.close(wcx),
            Cmd::Exit => self.request_exit(wcx),
            _ => return,
        }
        wcx.request(WindowRequest::Notify);
    }

    fn enabled(&self, cmd: Cmd, _: WinRead<'_>, cx: &App) -> Option<bool> {
        (cmd == Cmd::ReopenClosedWindow).then(|| !SessionStore::read(cx).closed_windows.is_empty())
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}

impl Root {
    /// The window's state for the session file (the process level saves every window's).
    pub(crate) fn window_session(&self, cx: &App) -> WindowSession {
        self.link.session(self.win_read(), cx)
    }

    /// The process level asks the window to quit (see [`WindowLink::request_exit`]).
    pub(crate) fn request_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_part(window_link::at, window, cx, WindowLink::request_exit);
    }
}

/// The window link part, for [`Root::with_part`]; it reads its own id instead of [`WinRead::id`].
pub(super) fn at(root: &mut Root) -> (&mut WindowLink, WinRead<'_>) {
    static NO_ID: WindowId = WindowId::empty();
    let facts = root.facts();
    (&mut root.link, WinRead::new(Some(&root.workspace.tabs), &NO_ID, root.panes.pane().pane_target(), facts))
}
